//! `/break-it` on the arc edge's range (`make_arc_edge` in cpp/bridge.cpp): every sketch
//! arc's range moved by whole turns as `Geom_TrimmedCurve::SetTrim` moves it
//! (`ElCLib::AdjustPeriodic`, its precision `min(sweep/2, 1e-9)`), so a revolve's surface of
//! revolution, built on such a trimmed curve of the edge's curve, has the face's own range.
//! Hostile ranges: arcs under 2e-9 rad across angle 0, starts at ±0, at and a hair under
//! 2π, a turn on or back, at ±π, arcs of more than π across 0, arcs in holes and walked
//! clockwise, revolves about the sketch's other axis, part turns and turns from elsewhere,
//! cuts, commons, and fuses, tight boxes, and random barrels.
//!
//! Every expected value is by hand, independent of OCCT: a solid of revolution's section at
//! each height is a set of annuli, and what a box beyond the plane y = Y0 leaves of an
//! annulus's turn is K(outer) − K(inner) for a closed-form K of the radius (`kept`), so its
//! volume is ∫∫ K′(x) dA over the profile, which Green's theorem makes ∮ K(x) dz along the
//! profile's boundary, counter-clockwise: each line and arc integrated along itself by
//! Gauss–Legendre, the integrand smooth on each. The exceptions are FreeCAD 1.1.3's volumes
//! in `BARRELS`, `STRIPS`, and `SEAMS`, OCCT's wrong results, accepted as FreeCAD's.

use super::kernel::kernel;
use super::logs::warnings_of;
use super::quadrature::integral;
use super::reach::{ends_off, farther_end_off, fuzzy_of, reach_of};

use std::cell::{Cell, RefCell};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::kernel::KernelWorker;
use silico_kernel::{Axis, BooleanOp, Curve, FaceRegions, Region, SketchPlane};
use silico_protocol::{Description, EdgeDescription, Primitive, ShapeData, THROUGH_ALL_FACTOR};

/// The bore of every ring here.
const INNER: f64 = 1.0;
/// The boxes here keep away y > Y0 (or y < −Y0): nearer the axis than any of the solids'
/// radii, so each cap below is a smooth function of its radius.
const Y0: f64 = 0.5;
/// Half the boxes' width and depth: wider than every solid here.
const HALF: f64 = 100.0;

fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

fn at([cx, cy]: [f64; 2], radius: f64, angle: f64) -> [f64; 2] {
    [
        cx + radius * libm::cos(angle),
        cy + radius * libm::sin(angle),
    ]
}

/// The arc of the circle of `radius` about `center` from angle `from` to `to`, as sent
/// (counter-clockwise where `to` is the larger), its points where the angles put them.
fn arc(center: [f64; 2], radius: f64, from: f64, to: f64) -> Curve {
    Curve::Arc {
        center,
        start: at(center, radius, from),
        end: at(center, radius, to),
        radius,
        start_angle: from,
        end_angle: to,
    }
}

fn ends(curve: &Curve) -> ([f64; 2], [f64; 2]) {
    match *curve {
        Curve::Line { start, end } | Curve::Arc { start, end, .. } => (start, end),
        Curve::Circle { .. } => unreachable!("no circles here"),
    }
}

/// A loop of `curves` closed by lines: each curve joined to the next by a line where its
/// end isn't the next one's start.
fn joined(curves: Vec<Curve>) -> Vec<Curve> {
    let mut out = Vec::new();
    for i in 0..curves.len() {
        let (_, end) = ends(&curves[i]);
        let (next, _) = ends(&curves[(i + 1) % curves.len()]);
        out.push(curves[i]);
        if end != next {
            out.push(line(end, next));
        }
    }
    out
}

fn xz(outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> FaceRegions {
    FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region { outer, holes }],
    }
}

const Z_AXIS: Axis = Axis {
    origin: [0.0; 3],
    direction: [0.0, 0.0, 1.0],
};
const X_AXIS: Axis = Axis {
    origin: [0.0; 3],
    direction: [1.0, 0.0, 0.0],
};

fn revolved(
    k: &mut KernelWorker,
    regions: &FaceRegions,
    axis: Axis,
    start: f64,
    turn: f64,
) -> ShapeData {
    let faces = k.make_faces(regions).unwrap();
    k.revolution(&faces.shape, axis, start, turn).unwrap().shape
}

/// The box from (−`half`, `low`, −`half`) to (`half`, `high`, `half`).
fn slab_of(k: &mut KernelWorker, half: f64, low: f64, high: f64) -> ShapeData {
    let block = k
        .make(Primitive::Box {
            dx: 2.0 * half,
            dy: high - low,
            dz: 2.0 * half,
        })
        .unwrap();
    k.translate(&block, [-half, low, -half]).unwrap().shape
}

/// The box beyond y = Y0: y > Y0 for a turn about z, which turns +x towards +y; y < −Y0
/// about x, which turns +z towards −y. Either way at angles in (0, π) from the profile.
fn beyond(k: &mut KernelWorker, axis: Axis) -> ShapeData {
    beyond_of(k, axis, HALF)
}

/// [`beyond`]'s box, `half` wide and deep each way and reaching `half` from the axis.
fn beyond_of(k: &mut KernelWorker, axis: Axis, half: f64) -> ShapeData {
    if axis == X_AXIS {
        slab_of(k, half, -half, -Y0)
    } else {
        slab_of(k, half, Y0, half)
    }
}

fn beyond_volume_of(half: f64) -> f64 {
    4.0 * half * half * (half - Y0)
}

/// The area of the disc of radius `rho` beyond a chord Y0 from its centre.
fn cap(rho: f64) -> f64 {
    if rho <= Y0 {
        return 0.0;
    }
    rho * rho * libm::acos(Y0 / rho) - Y0 * libm::sqrt(rho * rho - Y0 * Y0)
}

/// Of the sector of radius `rho` turning `turn` from the profile's side, what the box
/// leaves: the cap is at angles in (0, π), so inside every turn of π or more, and a quarter
/// turn holds half of it (the cap's half on the profile's side of the perpendicular).
fn kept(rho: f64, turn: f64) -> f64 {
    if turn >= PI {
        turn / 2.0 * rho * rho - cap(rho)
    } else {
        assert_eq!(turn, FRAC_PI_2, "only quarter turns below π");
        turn / 2.0 * rho * rho - cap(rho) / 2.0
    }
}

/// What the box takes of the same sector.
fn taken(rho: f64, turn: f64) -> f64 {
    turn / 2.0 * rho * rho - kept(rho, turn)
}

/// ∮ K(radius) d(along) over a region's loops, as each walks: ∫∫ K′(radius) dA over the
/// region, by Green's theorem, where `radius` is a point's distance from the axis and
/// `along` its place along it. About z (`about_x` false) that's the sketch's (x, y) = (r, z),
/// ∮ K(x) dy; about x it's (along, r) = (x, y), and −∮ K(y) dx = ∫∫ K′(y) dA.
fn by_hand(regions: &FaceRegions, about_x: bool, big_k: impl Fn(f64) -> f64) -> f64 {
    let mut sum = 0.0;
    for region in &regions.regions {
        for curves in region.loops() {
            for curve in curves {
                // The point and its derivative along the curve's parameter.
                let term = |p: [f64; 2], d: [f64; 2]| {
                    if about_x {
                        -big_k(p[1]) * d[0]
                    } else {
                        big_k(p[0]) * d[1]
                    }
                };
                sum += match *curve {
                    Curve::Line { start, end } => {
                        let d = [end[0] - start[0], end[1] - start[1]];
                        integral(0.0, 1.0, 16, |t| {
                            term([start[0] + t * d[0], start[1] + t * d[1]], d)
                        })
                    }
                    Curve::Arc {
                        center,
                        radius,
                        start_angle,
                        end_angle,
                        ..
                    } => integral(start_angle, end_angle, 64, |t| {
                        let d = [-radius * libm::sin(t), radius * libm::cos(t)];
                        term(at(center, radius, t), d)
                    }),
                    Curve::Circle { .. } => unreachable!("no circles here"),
                };
            }
        }
    }
    sum
}

/// Whether `got` is within `tolerance` of `want`, relative.
fn near(got: f64, want: f64, tolerance: f64) -> bool {
    (got - want).abs() <= tolerance * want.abs()
}

/// How near a whole revolve's volume is to its hand value: patch 0003's precise
/// integration, to round-off on a whole turn and 2e-9 on a part turn (revolution_measures.rs).
const SOLID: f64 = 2e-9;

/// A revolved `regions` (about `axis`, from `start`, turning `turn`) and what each boolean
/// with the box beyond Y0 leaves, against the hand values: each miss, said. The solid to
/// [`SOLID`], each boolean to `tolerance`: a boolean that skipped a face is off by 1e-3 or
/// more, and OCCT measures a cut surface of revolution up to 1.1e-7 off here (the about-x
/// common: 1.04e-7 high, its cut 4e-9 high, so their sum isn't the solid's; the same with
/// the arc split at angle 0, or at −0.1, so not the arc's range).
fn misses(
    k: &mut KernelWorker,
    what: &str,
    regions: &FaceRegions,
    axis: Axis,
    start: f64,
    turn: f64,
    tolerance: f64,
) -> Vec<String> {
    let against = Against {
        half: HALF,
        tolerance,
        reach: None,
        merged: 0.0,
    };
    outcome_against(k, what, regions, axis, start, turn, against).misses
}

/// The edges along which the face y = Y0 meets the caps of a whole turn about z, whose ends
/// OCCT can leave off their corners.
fn cap_edges(d: &Description) -> impl Iterator<Item = &EdgeDescription> {
    d.edges.iter().filter(|e| {
        let z = e.start[2];
        let on = |p: [f64; 3]| (p[1] - Y0).abs() < 1e-9 && (p[2] - z).abs() < 1e-9;
        e.curve.is_straight() && on(e.start) && on(e.end)
    })
}

/// The most that such an edge, ending 1 mm off its corner, can put the volume of `op`'s result
/// off, X × Y × Z: a third of each of its two faces' areas' error times how high the face is
/// over the point the volume is summed about, the mean of the result's corners, each counted
/// once an edge of each face ([`super::reach`]). The cap is in a plane of z, X × Y, so its area
/// is off by at most √(X² + Y²), at a height of at most Z; the other face is in y = Y0, X × Z,
/// so its area is off by at most Z (the edge runs along x), at a height of at most Y.
///
/// A fuse is as large as the box, `half` each way, but its cap is the `solid`'s, and the mean
/// of the box's own corners, all counted alike, is its middle, z = 0 and y halfway from Y0 to
/// `half`. The others are the solid's outside the box, so the mean is between the two: the cap
/// is at most as high over it as the solid reaches from z = 0, or as the solid is, and the
/// box's face at most half as high as the box is deep, or as far as the solid reaches past it.
///
/// By hand on [`BARRELS`]' first, whose cap's edge ends 3.19665e-5 past its corner: OCCT
/// measures the cap in the revolve's own frame, turned −1.7687 rad. There 0.980475 of that is
/// along y, and the cap reaches 2.61922 across x from it. So the cap's area is 3.19665e-5 ×
/// 0.980475 × 2.61922 = 8.2093e-5 over, and being 1.00058 over the corners' mean, it puts the
/// volume 8.2093e-5 × 1.00058 / 3 = 2.7380e-5 over. The box's face is level with that mean, so
/// it adds nothing. FreeCAD 1.1.3's common is 2.7380e-5 over its own with no fuzzy value.
fn cost_of_a_corner(op: BooleanOp, result: [[f64; 3]; 2], solid: [[f64; 3]; 2], half: f64) -> f64 {
    let sides = |[low, high]: [[f64; 3]; 2]| [0, 1, 2].map(|k| high[k] - low[k]);
    let [x, y, z] = sides(result);
    if op != BooleanOp::Fuse {
        return ((x * x + y * y).sqrt() * z + z * y) / 3.0;
    }
    let [x, y, _] = sides(solid);
    let cap_height = solid[1][2].max(0.0) - solid[0][2].min(0.0);
    let face_height = ((half - Y0) / 2.0).max(Y0 - solid[0][1]);
    ((x * x + y * y).sqrt() * cap_height + z * face_height) / 3.0
}

/// The box a revolve's booleans are made with, and how near each result is held.
#[derive(Clone, Copy)]
struct Against {
    /// [`beyond_of`]'s box, this wide each way.
    half: f64,
    /// How far each boolean's volume may be from its hand value, relative to it, or a fuse's
    /// relative to the solid's.
    tolerance: f64,
    /// How far off its corner OCCT can end an edge of such a boolean, if a result past
    /// `tolerance` may be off by what OCCT's reach costs too: what its open corners do
    /// ([`cost_of_a_corner`]), and `merged`.
    reach: Option<f64>,
    /// The volume of a part of the solid thinner than OCCT's reach, which a boolean may merge
    /// away; none, usually.
    merged: f64,
}

/// What [`outcome_against`] found.
struct Outcome {
    /// Each miss, said.
    misses: Vec<String>,
    /// The booleans further from their hand value than the tolerance alone, and held by what
    /// OCCT's reach costs them.
    excused: Vec<BooleanOp>,
    /// The cut's volume, the common's, and the fuse's.
    volumes: [f64; 3],
}

/// [`misses`] with the box and the bounds `against`.
fn outcome_against(
    k: &mut KernelWorker,
    what: &str,
    regions: &FaceRegions,
    axis: Axis,
    start: f64,
    turn: f64,
    against: Against,
) -> Outcome {
    let half = against.half;
    let about_x = axis == X_AXIS;
    let whole = by_hand(regions, about_x, |r| turn / 2.0 * r * r);
    let cut = by_hand(regions, about_x, |r| kept(r, turn));
    let common = by_hand(regions, about_x, |r| taken(r, turn));
    let solid = revolved(k, regions, axis, start, turn);
    let solid_box = k.summarize(&solid).unwrap().bounds.unwrap();
    let block = beyond_of(k, axis, half);
    let mut results = vec![("the solid".to_string(), solid.clone(), whole, None)];
    for (op, want) in [
        (BooleanOp::Cut, cut),
        (BooleanOp::Common, common),
        (BooleanOp::Fuse, beyond_volume_of(half) + cut),
    ] {
        let result = k.boolean(op, &solid, &block).unwrap().shape;
        results.push((format!("{op:?}"), result, want, Some(op)));
    }
    let (mut misses, mut excused, mut volumes) = (Vec::new(), Vec::new(), Vec::new());
    for (name, shape, want, op) in results {
        let s = k.summarize(&shape).unwrap();
        let off = (s.volume - want).abs();
        let strict = match op {
            None => SOLID * want,
            // The box is many times the solid, and exact: a fuse is held to the solid.
            Some(BooleanOp::Fuse) => against.tolerance * whole,
            Some(_) => against.tolerance * want,
        };
        let (mut within, mut ends) = (strict, String::new());
        if off > strict
            && let (Some(op), Some(reach), Some(bounds)) = (op, against.reach, s.bounds)
        {
            let d = k.describe(&shape).unwrap();
            // An end further off than OCCT reaches isn't its reach's doing: it's held to the
            // tolerance alone.
            let widest = cap_edges(&d).map(farther_end_off).fold(0.0, f64::max);
            within += against.merged;
            if widest <= reach {
                within += cap_edges(&d).map(ends_off).sum::<f64>()
                    * cost_of_a_corner(op, bounds, solid_box, half);
            }
            ends = format!("; an end {widest:e} off its corner, for OCCT's reach of {reach:e}");
            if off <= within {
                excused.push(op);
            }
        }
        if op.is_some() {
            volumes.push(s.volume);
        }
        if !(s.valid && off <= within) {
            misses.push(format!(
                "{what}, {name}: valid {}, volume {} for {want} within {within:e} (relative \
                 error {:e}){ends}",
                s.valid,
                s.volume,
                off / want.abs()
            ));
        }
    }
    Outcome {
        misses,
        excused,
        volumes: volumes.try_into().unwrap(),
    }
}

// ---- The hand rule itself ----

/// The barrel of revolution_measures.rs: x = 1 to the arc of the circle about (−3.5, 0) of
/// radius 8.5 through (4, −4), (5, 0), (4, 4), its angles ±atan2(4, 7.5).
fn barrel() -> FaceRegions {
    let a = libm::atan2(4.0, 7.5);
    xz(
        joined(vec![
            arc([-3.5, 0.0], 8.5, -a, a),
            line([INNER, 4.0], [INNER, -4.0]),
        ]),
        vec![],
    )
}

#[test]
fn the_hand_rule_gives_the_barrels_closed_form() {
    // The barrel's volume, π (668 − 128/3 + 2c (30 + R² asin(4/R))) with c = −3.5 and
    // R = 8.5: 526.3343139891515 (revolution_measures.rs). And the rule's cut on a plain
    // tube, the annulus 1 ≤ r ≤ 5, 8 high: 8 (K(5) − K(1)).
    let whole = by_hand(&barrel(), false, |r| PI * r * r);
    assert!(near(whole, 526.334_313_989_151_5, 1e-14), "{whole}");
    let tube = xz(
        joined(vec![
            line([INNER, -4.0], [5.0, -4.0]),
            line([5.0, 4.0], [INNER, 4.0]),
        ]),
        vec![],
    );
    let cut = by_hand(&tube, false, |r| kept(r, TAU));
    assert!(near(cut, 8.0 * (kept(5.0, TAU) - kept(INNER, TAU)), 1e-14));
    // A cap by hand at ρ = 1: the segment beyond the chord at 1/2, π/3 − √3/4.
    assert!(near(cap(1.0), PI / 3.0 - libm::sqrt(3.0) / 4.0, 1e-15));
}

// ---- Arcs under 2e-9 rad across angle 0 ----

/// A tube, bore 1, wall x = 5, z from −4 to 4, its wall's middle `band`: an arc within
/// 1e-16 of x = 5 between two cylinders.
fn banded_tube(band: Curve) -> FaceRegions {
    let (low, high) = ends(&band);
    xz(
        vec![
            line([INNER, -4.0], [5.0, -4.0]),
            line([5.0, -4.0], low),
            band,
            line(high, [5.0, 4.0]),
            line([5.0, 4.0], [INNER, 4.0]),
            line([INNER, 4.0], [INNER, -4.0]),
        ],
        vec![],
    )
}

#[test]
fn an_arc_under_2e_9_rad_a_hair_off_symmetric_about_angle_0_keeps_its_surfaces_range() {
    // BREAKS (fixed): the edge's range and its revolved surface's domain were a turn apart.
    // The arc from −5.549279854515954e-10 to 5.549273573009629e-10 (1.1e-9 rad; radius
    // 150, a band 1.7e-7 high) starts within half its sweep (SetTrim's precision, under
    // 1e-9) of angle 0: make_arc_edge's AdjustPeriodic moves its start up a turn, to
    // 5.549276593797003e-10 below 2π, under the precision (5.549276713762792e-10), so down
    // a turn again, rounded: the edge's range is [−5.549276593797003e-10, ...], its sweep
    // 3.3e-16 shorter. BRepSweep_Rotation's Geom_TrimmedCurve runs SetTrim on that range,
    // its precision from that sweep, 5.549275083403316e-10, and the start's distance below
    // 2π is no longer under it: the trimmed curve's domain, the surface's, is
    // [2π − 5.5e-10, ...], a turn from the face's pcurves, and the cut skips the band
    // (BOPAlgo_AlertIntersectionOfPairOfShapesFailed), the defect the fix closed. The
    // volume is right only because the band is 1.7e-7 high; were that alert refused,
    // these would be refused. The same arcs symmetric get no
    // alert. Fixed by running AdjustPeriodic until it changes nothing, a fixed point of
    // SetTrim: in a Python model of the two calls, each of the 4,202 ranges among 2e6
    // random ones that SetTrim moves again (every one with a sweep under 2e-9) settles on
    // the second run. Only the boolean's log shows the alert, so this runs in process.
    let block = silico_kernel::translate(
        &silico_kernel::make_box(2.0 * HALF, HALF - Y0, 2.0 * HALF).unwrap(),
        [-HALF, Y0, -HALF],
    )
    .unwrap()
    .shape;
    let want = 8.0 * (kept(5.0, TAU) - kept(INNER, TAU));
    let mut wrong = Vec::new();
    for (from, to) in [
        (-5.549_279_854_515_954e-10, 5.549_273_573_009_629e-10),
        (-8.958_384_352_254_341e-10, 8.958_377_660_109_311e-10),
        // Controls: symmetric, which settle at once.
        (-5.549_276e-10, 5.549_276e-10),
        (-8.958_381e-10, 8.958_381e-10),
    ] {
        let regions = banded_tube(arc([5.0 - 150.0, 0.0], 150.0, from, to));
        let faces = silico_kernel::make_faces(&regions).unwrap().shape;
        let tube = silico_kernel::revolution(&faces, &Z_AXIS, 0.0, TAU)
            .unwrap()
            .shape;
        let (cut, text) = warnings_of(|| {
            silico_kernel::boolean(BooleanOp::Cut, &tube, &block)
                .unwrap()
                .shape
        });
        let s = silico_kernel::summarize(&cut).unwrap();
        if !(s.valid && near(s.volume, want, 1e-9))
            || text.contains("IntersectionOfPairOfShapesFailed")
        {
            wrong.push(format!(
                "[{from:e}, {to:e}]: valid {}, volume {} for {want}; {}",
                s.valid,
                s.volume,
                text.trim()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_band_turning_a_micro_radian_is_cut_by_a_box_or_is_occts_known_wrong_answer() {
    // Found by /break-it, a known wrong result (docs/ports/booleans.md), not the range's:
    // it's the same from angle 0, where nothing is adjusted, and on a torus. A tube whose
    // wall has a band of arc turning 1e-6 rad (radius 150, 1.5e-4 high), of a circle
    // reaching the axis (a surface of revolution) or not (a torus), less the box beyond
    // y = 0.5, comes back whole, 8 · 24π = 603.186 for 333.873, "valid", 14 faces, with no
    // warning; FreeCAD 1.1.3's `Shape.cut` gives the same (2026-10-25). With FreeCAD 1.1.3's
    // fuzzy value the torus's band is cut right (FreeCAD 1.1.3's `cut([box], -1.0)`:
    // 333.8732359), and the others are too against a box 200 wide (a fuzzy value of 3e-4),
    // but not against one at the tube's own scale, as here ([`THROUGH_ALL_FACTOR`] times its
    // diagonal each way, as a through-all tool is: 1.0e-4). Turning 1e-5 rad it's right, and
    // a band of line of the same height (a cylinder) is right. Silico takes OCCT's answer,
    // as FreeCAD does: each cut is right to 1e-9, or, for the two bands of revolution, that
    // wrong one, so OCCT giving any other fails here, and a fixed OCCT passes. The uncut
    // tube is also what the range's defect gave, so this documents OCCT's result and doesn't
    // guard the range fix: the tests above and below do.
    let mut k = kernel();
    let diagonal = (10.0f64 * 10.0 + 10.0 * 10.0 + 8.0 * 8.0).sqrt();
    let half = THROUGH_ALL_FACTOR * diagonal;
    let block = beyond_of(&mut k, Z_AXIS, half);
    let want = 8.0 * (kept(5.0, TAU) - kept(INNER, TAU));
    let whole = 8.0 * PI * (5.0 * 5.0 - INNER * INNER);
    let r = 150.0;
    let mut wrong = Vec::new();
    for (what, band, may_be_known) in [
        (
            "of revolution, across 0",
            arc([5.0 - r, 0.0], r, -5e-7, 5e-7),
            true,
        ),
        (
            "of revolution, from 0",
            arc([5.0 - r, 0.0], r, 0.0, 1e-6),
            true,
        ),
        (
            "of a torus, about π",
            arc([5.0 + r, 0.0], r, PI + 5e-7, PI - 5e-7),
            false,
        ),
        // Turning 1e-5 rad: right.
        (
            "of revolution, turning 1e-5 rad",
            arc([5.0 - r, 0.0], r, -5e-6, 5e-6),
            false,
        ),
    ] {
        let tube = revolved(&mut k, &banded_tube(band), Z_AXIS, 0.0, TAU);
        let cut = k.boolean(BooleanOp::Cut, &tube, &block).unwrap().shape;
        let s = k.summarize(&cut).unwrap();
        let right = near(s.volume, want, 1e-9);
        let known = may_be_known && (near(s.volume, whole, 1e-9), s.faces) == (true, 14);
        if !(s.valid && (right || known)) {
            wrong.push(format!(
                "a band {what}: valid {}, {} faces, volume {} for {want} (or {whole} whole)",
                s.valid, s.faces, s.volume
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// ---- Starts at and around the period's ends ----

/// A barrel's upper part: the arc of the circle about (c, 0) of radius `r`, from the true
/// angle `from` up to the angle where it meets z = 4, sent as those angles plus `shift`;
/// closed by z = 4, the bore, and z at its start.
fn barrel_from(c: f64, r: f64, from: f64, shift: f64) -> FaceRegions {
    let top = libm::asin(4.0 / r);
    let mut side = arc([c, 0.0], r, from + shift, top + shift);
    // The ends where the true angles put them (the shifted ones round differently).
    if let Curve::Arc { start, end, .. } = &mut side {
        *start = at([c, 0.0], r, from);
        *end = at([c, 0.0], r, top);
    }
    let (low, high) = ends(&side);
    xz(
        joined(vec![side, line([INNER, high[1]], [INNER, low[1]])]),
        vec![],
    )
}

#[test]
fn starts_at_and_a_hair_from_the_periods_ends_are_cut_as_by_hand() {
    // The barrel's circle (about (−3.5, 0), radius 8.5) from each start up to z = 4, its
    // angles sent as they are, a turn on, and a turn back: the start at ±0, PConfusion and
    // half of it below 0 (2π − PConfusion and 2π − PConfusion/2 a turn on, AdjustPeriodic's
    // edge) and a hair either side, the double just under 2π less 2π, the least normal
    // number below 0, 1e-12 below, and a plain −0.3. Each revolved, cut, commoned, and
    // fused with the box beyond y = 0.5.
    let mut k = kernel();
    let mut wrong = Vec::new();
    let just_under_turn = f64::from_bits(TAU.to_bits() - 1) - TAU;
    for from in [
        0.0,
        -0.0,
        -1e-9,
        -5e-10,
        -1e-9 * (1.0 + 1e-7),
        -1e-9 * (1.0 - 1e-7),
        just_under_turn,
        -f64::MIN_POSITIVE,
        -1e-12,
        -0.3,
    ] {
        for shift in [0.0, TAU, -TAU] {
            let regions = barrel_from(-3.5, 8.5, from, shift);
            for turn in [TAU, 1.5 * PI] {
                wrong.extend(misses(
                    &mut k,
                    &format!("from {from:e} sent {shift:+} turning {turn}"),
                    &regions,
                    Z_AXIS,
                    0.0,
                    turn,
                    // The barrel about z, cut, to 2e-9 (revolution_measures.rs).
                    2e-9,
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_arc_of_more_than_half_a_turn_across_0_is_cut_as_by_hand() {
    // A D: the arc of the circle about (6, 0) of radius 10 from −2 to 2 rad (229°, across
    // 0, x from 1.84 to 16 and back), closed by its chord x = 6 + 10 cos 2. Its circle
    // reaches the axis. Sent as is, a turn back (from −2 − 2π, below −π), and a turn on.
    let mut k = kernel();
    let mut wrong = Vec::new();
    for shift in [0.0, -TAU, TAU] {
        let mut side = arc([6.0, 0.0], 10.0, -2.0 + shift, 2.0 + shift);
        if let Curve::Arc { start, end, .. } = &mut side {
            *start = at([6.0, 0.0], 10.0, -2.0);
            *end = at([6.0, 0.0], 10.0, 2.0);
        }
        let regions = xz(joined(vec![side]), vec![]);
        for turn in [TAU, 1.5 * PI, FRAC_PI_2] {
            wrong.extend(misses(
                &mut k,
                &format!("sent {shift:+}, turning {turn}"),
                &regions,
                Z_AXIS,
                0.0,
                turn,
                5e-7,
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_barrel_across_angle_pi_left_of_the_axis_is_its_mirror() {
    // The barrel mirrored to x < 0: its arc of the circle about (3.5, 0) from π − α to
    // π + α (the core's angles: atan2's start, its end a turn on), and the same from
    // −π − α to −π + α (below −π). Turned a whole turn about z it's the barrel's solid, and
    // the box beyond y = 0.5 takes the same from it: the barrel's own hand values.
    let mut k = kernel();
    let a = libm::atan2(4.0, 7.5);
    let mut wrong = Vec::new();
    for (from, to) in [(PI - a, PI + a), (-PI - a, -PI + a)] {
        let mut side = arc([3.5, 0.0], 8.5, from, to);
        if let Curve::Arc { start, end, .. } = &mut side {
            *start = [-4.0, 4.0];
            *end = [-4.0, -4.0];
        }
        let regions = xz(
            joined(vec![side, line([-INNER, -4.0], [-INNER, 4.0])]),
            vec![],
        );
        let solid = revolved(&mut k, &regions, Z_AXIS, 0.0, TAU);
        let block = beyond(&mut k, Z_AXIS);
        let cut = k.boolean(BooleanOp::Cut, &solid, &block).unwrap().shape;
        for (what, shape, want) in [
            ("whole", &solid, by_hand(&barrel(), false, |r| PI * r * r)),
            ("cut", &cut, by_hand(&barrel(), false, |r| kept(r, TAU))),
        ] {
            let s = k.summarize(shape).unwrap();
            if !(s.valid && near(s.volume, want, 2e-9)) {
                wrong.push(format!(
                    "[{from}, {to}] {what}: valid {}, volume {} for {want}",
                    s.valid, s.volume
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// ---- Holes, and arcs walked clockwise ----

#[test]
fn arcs_across_angle_0_in_holes_either_way_round_are_cut_as_by_hand() {
    // Two rings with a void bounded by the barrel's arc. In the first, the void is the lens
    // between x = 4 and the arc, and the hole, clockwise, walks the arc clockwise (sent end
    // first, its angles swapped: about the reversed normal); in the second, the void is
    // between the arc and x = 6, and the hole walks the arc counter-clockwise.
    let a = libm::atan2(4.0, 7.5);
    let exact = |mut side: Curve, from: [f64; 2], to: [f64; 2]| {
        if let Curve::Arc { start, end, .. } = &mut side {
            *start = from;
            *end = to;
        }
        side
    };
    let lens = vec![
        line([4.0, -4.0], [4.0, 4.0]),
        exact(arc([-3.5, 0.0], 8.5, a, -a), [4.0, 4.0], [4.0, -4.0]),
    ];
    let outside = joined(vec![
        line([6.0, -4.0], [4.0, -4.0]),
        exact(arc([-3.5, 0.0], 8.5, -a, a), [4.0, -4.0], [4.0, 4.0]),
        line([4.0, 4.0], [6.0, 4.0]),
    ]);
    let rectangle = |right: f64| {
        joined(vec![
            line([INNER, -5.0], [right, -5.0]),
            line([right, 5.0], [INNER, 5.0]),
        ])
    };
    let mut k = kernel();
    let mut wrong = Vec::new();
    for (what, regions) in [
        ("the lens", xz(rectangle(6.0), vec![lens])),
        ("outside the arc", xz(rectangle(7.0), vec![outside])),
    ] {
        for turn in [TAU, 1.5 * PI, FRAC_PI_2] {
            wrong.extend(misses(
                &mut k,
                &format!("{what}, turning {turn}"),
                &regions,
                Z_AXIS,
                0.0,
                turn,
                5e-7,
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// ---- About the sketch's other axis ----

/// A profile above the x axis whose right side is the arc of the circle about (0, 3) of
/// radius 4 from −0.5 to 0.5 rad, across its angle 0, closed by lines to x = 0. Turned
/// about x, the circle reaches the axis (3 < 4): a surface of revolution.
fn above_x() -> FaceRegions {
    let side = arc([0.0, 3.0], 4.0, -0.5, 0.5);
    let (low, high) = ends(&side);
    xz(
        joined(vec![side, line([0.0, high[1]], [0.0, low[1]])]),
        vec![],
    )
}

#[test]
fn an_arc_across_angle_0_turned_about_the_sketchs_x_axis_is_cut_as_by_hand() {
    // Turned about x from +z towards −y, so the box is beyond y = −0.5. Whole turns, part
    // turns, and a whole turn from −π/2 and from 1.
    let mut k = kernel();
    let regions = above_x();
    let mut wrong = Vec::new();
    for (start, turn) in [
        (0.0, TAU),
        (0.0, 1.5 * PI),
        (0.0, FRAC_PI_2),
        (-FRAC_PI_2, TAU),
        (1.0, TAU),
    ] {
        wrong.extend(misses(
            &mut k,
            &format!("from {start}, turning {turn}"),
            &regions,
            X_AXIS,
            start,
            turn,
            5e-7,
        ));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_arc_across_angle_0_turned_about_x_has_its_tight_box() {
    // From (0, −h, −h) to (4, h, h), h = 3 + 4 sin 0.5 (the top line's height): the arc's
    // farthest x, 4, at angle 0; turned, the top corner's circle.
    let mut k = kernel();
    let solid = revolved(&mut k, &above_x(), X_AXIS, 0.0, TAU);
    let [low, high] = k.summarize(&solid).unwrap().bounds.unwrap();
    let h = 3.0 + 4.0 * libm::sin(0.5);
    for (got, want) in low.iter().chain(&high).zip([0.0, -h, -h, 4.0, h, h]) {
        assert!((got - want).abs() < 1e-6, "{low:?} {high:?}");
    }
}

// ---- Random barrels ----

/// A barrel: the arc of the circle about (c, zc) of radius r from the true angle `from` to
/// `to` (from ≤ 0 < to, each within 0.95 π/2, so the arc rises), sent with `shift` added,
/// and split at angle 0 into two arcs where `split`; closed by lines to the bore.
#[derive(Debug, Clone, Copy)]
struct Barrel {
    c: f64,
    zc: f64,
    r: f64,
    from: f64,
    to: f64,
    shift: f64,
    split: bool,
}

impl Barrel {
    fn regions(&self) -> FaceRegions {
        let centre = [self.c, self.zc];
        let piece = |from: f64, to: f64| {
            let mut side = arc(centre, self.r, from + self.shift, to + self.shift);
            if let Curve::Arc { start, end, .. } = &mut side {
                *start = at(centre, self.r, from);
                *end = at(centre, self.r, to);
            }
            side
        };
        let mut sides = if self.split {
            vec![piece(self.from, 0.0), piece(0.0, self.to)]
        } else {
            vec![piece(self.from, self.to)]
        };
        let (low, _) = ends(&sides[0]);
        let (_, high) = ends(&sides[sides.len() - 1]);
        sides.push(line([INNER, high[1]], [INNER, low[1]]));
        xz(joined(sides), vec![])
    }

    /// The tight box of a whole turn by hand: out to the arc's farthest x, c + r at angle 0,
    /// and from the arc's lower end to its upper.
    fn bounds(&self) -> [f64; 6] {
        let x = self.c + self.r;
        let z = |t: f64| self.zc + self.r * libm::sin(t);
        [-x, -x, z(self.from), x, x, z(self.to)]
    }

    /// The box its booleans are made with, at its own scale as a through-all tool is:
    /// [`THROUGH_ALL_FACTOR`] times its whole turn's diagonal each way from the axis.
    fn half(&self) -> f64 {
        let [x0, y0, z0, x1, y1, z1] = self.bounds();
        let (dx, dy, dz) = (x1 - x0, y1 - y0, z1 - z0);
        let diagonal = (dx * dx + dy * dy + dz * dz).sqrt();
        THROUGH_ALL_FACTOR * diagonal
    }

    /// OCCT's reach t ([`reach_of`]) in the booleans of this barrel, turning `turn`, with the
    /// box at its own scale.
    fn reach(&self, turn: f64) -> f64 {
        let half = self.half();
        // A quarter turn, from +x towards +y, never goes below y = 0.
        let depth = if turn > PI {
            half + self.bounds()[3]
        } else {
            half
        };
        reach_of(fuzzy_of([2.0 * half, depth, 2.0 * half]))
    }

    /// How far OCCT takes ends in at the corners those booleans make: where two edges cross
    /// at θ, t / sin θ + t (docs/ports/booleans.md). The box's face y = Y0 crosses each circle
    /// of the barrel's caps, of radius ρ, where cos θ = Y0 / ρ, and every ρ is at least the
    /// bore's.
    fn corner_reach(&self, turn: f64) -> f64 {
        let (t, cos) = (self.reach(turn), Y0 / INNER);
        t / (1.0 - cos * cos).sqrt() + t
    }

    /// How this barrel's booleans are held, turning `turn`, with the box at its own scale: to
    /// 5e-7, as before the fuzzy value, but for what OCCT's reach costs, which is what it costs
    /// FreeCAD 1.1.3 ([`BARRELS`], [`STRIPS`]):
    /// - it can end an edge off its corner by its reach there ([`Barrel::corner_reach`]), and
    ///   the result is off by what that costs ([`cost_of_a_corner`]);
    /// - a part thinner than its reach t can merge away: here only the strip below z = `zc`
    ///   that a wall split at angle 0 has, at most an annulus as wide as the barrel, `turn` of
    ///   it.
    fn against(&self, turn: f64) -> Against {
        let [_, _, low, x1, ..] = self.bounds();
        let strip = self.zc - low;
        let thin = self.split && strip <= self.reach(turn);
        Against {
            half: self.half(),
            tolerance: 5e-7,
            reach: Some(self.corner_reach(turn)),
            merged: if thin {
                strip * turn / 2.0 * (x1 * x1 - INNER * INNER)
            } else {
                0.0
            },
        }
    }

    /// The radius of this barrel's wall at the arc's angle `t`.
    fn radius(&self, t: f64) -> f64 {
        self.c + self.r * libm::cos(t)
    }

    /// The radii of the circles the face y = Y0 crosses this barrel at, each once, the least
    /// first: the bore's, the caps', and its widest, where a wall split at angle 0 has an
    /// edge, and where the section's curve on one that isn't turns level.
    fn circles(&self) -> Vec<f64> {
        let mut circles = vec![
            INNER,
            self.radius(self.from),
            self.radius(self.to),
            self.radius(0.0),
        ];
        circles.sort_by(f64::total_cmp);
        circles.dedup();
        circles
    }

    /// Whether the seam of this barrel's whole turn from `start` passes such a crossing within
    /// twice what OCCT takes in there ([`Barrel::corner_reach`]). A boolean then can take the
    /// seam and the section for one, or the corners they end in, and be off by anything, or
    /// invalid, as FreeCAD 1.1.3's is ([`SEAMS`]). They're wrong up to 1.2 times that far, at
    /// the widest circle, where the two run side by side.
    fn seam_meets_the_section(&self, start: f64) -> bool {
        self.circles().into_iter().any(|radius| {
            let across = (radius * radius - Y0 * Y0).sqrt();
            let (x, y) = (radius * libm::cos(start), radius * libm::sin(start));
            libm::hypot(x.abs() - across, y - Y0) <= 2.0 * self.corner_reach(TAU)
        })
    }
}

fn barrels() -> impl Strategy<Value = Barrel> {
    let edge_starts = prop_oneof![
        Just(0.0),
        Just(-0.0),
        Just(-1e-12),
        Just(-5e-10),
        Just(-1e-9),
        Just(-2e-9),
        Just(-1e-6),
    ];
    (
        2.0f64..15.0,
        // The arc's farthest x, as a share of the way from the bore plus 1/2 to twice r.
        0.0f64..1.0,
        -3.0f64..3.0,
        prop_oneof![1 => edge_starts.prop_map(|s| (s, true)), 3 => (0.0f64..1.0).prop_map(|s| (s, false))],
        0.02f64..1.0,
        prop_oneof![Just(0.0), Just(TAU), Just(-TAU)],
        any::<bool>(),
    )
        .prop_filter_map(
            "an arc that keeps to x > 1.2 and rises",
            |(r, share, zc, (start, exact), to_share, shift, split)| {
                // c + r between 1.5 and 2r (so |c| < r: the circle reaches the axis), off r
                // (a centre on the axis is a sphere).
                let far = INNER + 0.5 + share * (2.0 * r - INNER - 0.5);
                let c = far - r;
                if c.abs() < 1e-3 || c.abs() >= r {
                    return None;
                }
                // The widest angle with x ≥ 1.2.
                let m = (INNER + 0.2 - c) / r;
                let limit = 0.95 * FRAC_PI_2;
                let widest = if m <= 0.0 {
                    limit
                } else {
                    libm::acos(m).min(limit)
                };
                if widest < 0.05 {
                    return None;
                }
                let from = if exact { start } else { -start * widest };
                let to = to_share * widest;
                // Split pieces worth the name.
                let split = split && from < -1e-6;
                Some(Barrel {
                    c,
                    zc,
                    r,
                    from,
                    to,
                    shift,
                    split,
                })
            },
        )
}

thread_local! {
    static WORKER: RefCell<Option<KernelWorker>> = const { RefCell::new(None) };
}

fn with_worker<T>(f: impl FnOnce(&mut KernelWorker) -> T) -> T {
    WORKER.with(|cell| {
        let mut slot = cell.borrow_mut();
        f(slot.get_or_insert_with(kernel))
    })
}

#[test]
fn a_random_barrel_across_angle_0_is_cut_commoned_and_fused_as_by_hand() {
    let (parts, fuses) = (Cell::new(0), Cell::new(0));
    let config = ProptestConfig {
        cases: 200,
        // Barrels whose seam meets the section, below: about one round in 45 has one, so more
        // than three is one seed in a hundred million.
        max_global_rejects: 3,
        failure_persistence: None,
        // Fixed, so a red run is red every time.
        rng_seed: proptest::test_runner::RngSeed::Fixed(0xa5c0_0000),
        ..ProptestConfig::default()
    };
    proptest!(config, |(
        barrel in barrels(),
        turn in prop_oneof![Just(TAU), Just(1.5 * PI), Just(FRAC_PI_2)],
        start in prop_oneof![Just(0.0), -PI..PI],
    )| {
        // A part turn from elsewhere would hold another share of the cap: whole turns only
        // from elsewhere.
        let start = if turn == TAU { start } else { 0.0 };
        // A part turn's seam is y = 0, far from the section.
        prop_assume!(!barrel.seam_meets_the_section(start));
        let regions = barrel.regions();
        let [x0, _, z0, x1, _, z1] = barrel.bounds();
        let half = barrel.half();
        prop_assert!(
            half > x1.max(-x0).max(z1.abs()).max(z0.abs()).max(Y0),
            "{barrel:?}"
        );
        let misses = with_worker(|k| {
            let what = format!("{barrel:?} from {start}");
            let against = barrel.against(turn);
            let Outcome {
                mut misses,
                excused,
                ..
            } = outcome_against(k, &what, &regions, Z_AXIS, start, turn, against);
            let fused = excused.contains(&BooleanOp::Fuse);
            fuses.set(fuses.get() + u32::from(fused));
            parts.set(parts.get() + u32::from(excused.len() > usize::from(fused)));
            if turn == TAU && start == 0.0 {
                let solid = revolved(k, &regions, Z_AXIS, 0.0, TAU);
                let [low, high] = k.summarize(&solid).unwrap().bounds.unwrap();
                let want = barrel.bounds();
                if low
                    .iter()
                    .chain(&high)
                    .zip(want)
                    .any(|(got, want)| (got - want).abs() > 1e-6)
                {
                    misses.push(format!("{barrel:?}: box {low:?} {high:?} for {want:?}"));
                }
            }
            misses
        });
        prop_assert!(misses.is_empty(), "{}", misses.join("\n"));
    });
    // About one barrel in 1,500 has a cut or common that is (8 of 12,000, over 60 random
    // seeds), so more than 4 of a round's 200 is one seed in millions; and one in 360 a fuse
    // (33 of the same), so more than 8 is one in a hundred million. A fuse is off oftener: its
    // corner is on the box's far wider face too.
    assert!(
        parts.get() <= 4 && fuses.get() <= 8,
        "{} barrels' cuts or commons and {} fuses off by OCCT's reach",
        parts.get(),
        fuses.get()
    );
}

/// A barrel on z = 0, its wall one arc.
const fn whole(c: f64, r: f64, from: f64, to: f64) -> Barrel {
    Barrel {
        c,
        zc: 0.0,
        r,
        from,
        to,
        shift: 0.0,
        split: false,
    }
}

/// Barrels the random ones turned up (#571), shrunk: each, turned whole from an angle, and the
/// volumes FreeCAD 1.1.3's `-1.0` cut, common, and fuse of it with its box have. A cut or
/// common of each is off by more than 5e-7, OCCT's doing under FreeCAD's fuzzy value, and so
/// FreeCAD's too: the first's common is 28.7898610 by hand. With no fuzzy value FreeCAD's are
/// right to 2.3e-8. One end of an edge of the section y = 1/2 is up to half the fuzzy value off
/// its corner; the corners, and the section's curves, are where they should be.
const BARRELS: [(Barrel, f64, [f64; 3]); 13] = [
    (
        whole(
            1.403380934828768,
            2.3349399547985525,
            0.0,
            1.0295097765253467,
        ),
        -1.768729943206144,
        [38.54871192175044, 28.789888200304784, 40180.52242162428],
    ),
    (
        whole(
            -1.4688107943764184,
            11.500689679132027,
            0.0,
            0.9257813512389758,
        ),
        -1.6677823090333483,
        [1161.201097817419, 1019.8795188247527, 868647.2735905619],
    ),
    (
        whole(-0.3425942583106465, 2.0, 0.0, 0.6119013185076291),
        -1.1779673391849368,
        [3.142248009427121, 1.862517728667456, 3520.0991108447447],
    ),
    (
        whole(
            -1.1881522302678853,
            10.051904458947172,
            -0.8943323652315698,
            0.026618408852720644,
        ),
        1.478253508707288,
        [823.954980840438, 713.7473135888246, 598236.7068098073],
    ),
    (
        whole(
            -4.017170143323442,
            5.814527578129095,
            0.0,
            0.009145240071525805,
        ),
        1.8557260137722709,
        [0.22973513070523374, 0.14282631734240037, 4121.651065421928],
    ),
    (
        whole(
            0.39081035553664467,
            2.2328850655878854,
            0.0,
            0.28826687803385953,
        ),
        -1.7737935500303954,
        [6.737850774910014, 4.680540694385053, 13175.963090704428],
    ),
    (
        whole(
            0.07097630786081588,
            8.348326851089555,
            0.0,
            0.028702822606539415,
        ),
        1.5086553968287297,
        [28.079886428823883, 24.506876147903604, 440690.3398114923],
    ),
    (
        whole(
            2.673744736464011,
            8.640964949225477,
            -0.29096653774214987,
            0.029845130209103034,
        ),
        1.529208860496725,
        [563.6089848157977, 507.5302518624857, 1084655.78821859],
    ),
    (
        whole(
            -1.7819359415960907,
            13.113335008362773,
            -1.2209629610838146,
            0.7596611215323245,
        ),
        -1.6409654927217148,
        [3309.0181561959016, 2944.3370121764237, 1874143.591973613],
    ),
    (
        whole(
            11.311879791511886,
            13.260029575083736,
            0.0,
            0.37724668146157053,
        ),
        -1.552922545682832,
        [4624.507235727085, 4396.8188266514035, 11115029.565010924],
    ),
    (
        whole(
            6.346174176673511,
            7.700805040080882,
            0.0,
            0.6749720909671885,
        ),
        -1.5265312899028542,
        [1434.5853910109604, 1313.7876248560733, 2101777.280093564],
    ),
    (
        whole(
            -5.860004728689887,
            14.820161058632763,
            0.0,
            0.02148530467737457,
        ),
        -1.5184275899898891,
        [42.18855489504188, 37.095719960026095, 531582.7572885887],
    ),
    (
        whole(
            -5.4096982246374115,
            11.287254954107892,
            -0.3465523147271211,
            0.8642019169767905,
        ),
        1.47929276638001,
        [534.3791255695379, 434.86050819483484, 291602.64516972046],
    ),
];

/// Holds `barrel`'s cut, common, and fuse, turned `turn` from `start`, to its bounds and to
/// FreeCAD's volumes, and its cut or common to being further off than 5e-7: else OCCT gets them
/// right now, and needs no allowance.
fn is_off_as_freecads(
    k: &mut KernelWorker,
    barrel: Barrel,
    start: f64,
    turn: f64,
    freecads: [f64; 3],
) -> Vec<String> {
    let what = format!("{barrel:?} from {start}");
    let against = barrel.against(turn);
    let outcome = outcome_against(k, &what, &barrel.regions(), Z_AXIS, start, turn, against);
    let mut misses = outcome.misses;
    if outcome.excused.iter().all(|op| *op == BooleanOp::Fuse) {
        misses.push(format!("{what}: its cut and common right to 5e-7"));
    }
    // To FreeCAD's integration, OCCT's default, up to 2.3e-8 off on a surface of revolution;
    // the fuse's error is the barrel's too, so it's held to that part of it.
    let [cut, common, _] = freecads;
    let parts = [cut, common, cut + common];
    for ((got, freecads), part) in outcome.volumes.into_iter().zip(freecads).zip(parts) {
        if (got - freecads).abs() > 3e-8 * part {
            misses.push(format!("{what}: volume {got}, FreeCAD's {freecads}"));
        }
    }
    misses
}

#[test]
fn barrels_occt_leaves_a_corner_of_open_are_off_by_no_more_than_it_costs() {
    let mut k = kernel();
    let misses: Vec<String> = BARRELS
        .into_iter()
        .flat_map(|(barrel, start, freecads)| {
            is_off_as_freecads(&mut k, barrel, start, TAU, freecads)
        })
        .collect();
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// Barrels split at angle 0 whose lower arc is thinner than the fuzzy value, each with its
/// turn and FreeCAD's volumes as [`BARRELS`]' are: one a random round turned up (seed
/// 1571552152168066388), and what it shrank to. Their strips are 1.47e-4 high for f =
/// 1.66e-4, and 1.03e-5 for 2.62e-5, and the kernel merges what of them it can: the second's
/// common is 1.410e-5 short, its strip there holding 1.486e-5 (the strip's height times the
/// annulus's share beyond y = Y0, 1.4484). With no fuzzy value FreeCAD's are right on the
/// first and invalid or empty on the second.
const STRIPS: [(Barrel, f64, [f64; 3]); 2] = [
    (
        Barrel {
            c: -3.705857555104229,
            zc: -0.9597786915307959,
            r: 13.315099507645057,
            from: -1.1032487494750768e-5,
            to: 0.25947972320926666,
            shift: TAU,
            split: true,
        },
        FRAC_PI_2,
        [14.521178187348223, 223.062017004935, 671578.7038675367],
    ),
    (
        Barrel {
            split: true,
            ..whole(-0.5, 2.0, -5.1287290552395305e-6, 0.011096220659601431)
        },
        TAU,
        [
            0.05502411865265847,
            0.032139530253359645,
            2371.0694684445484,
        ],
    ),
];

#[test]
fn a_barrels_strip_thinner_than_the_fuzzy_value_may_merge_away_and_a_thicker_one_is_kept() {
    let mut k = kernel();
    for (barrel, turn, freecads) in STRIPS {
        let misses = is_off_as_freecads(&mut k, barrel, 0.0, turn, freecads);
        assert!(misses.is_empty(), "{}", misses.join("\n"));
    }
    // 4e-5 high for the same f as the second's: kept, so held to 5e-7 as any other.
    let thicker = Barrel {
        split: true,
        ..whole(-0.5, 2.0, -2e-5, 0.011)
    };
    let strict = Against {
        reach: None,
        merged: 0.0,
        ..thicker.against(TAU)
    };
    let kept = outcome_against(
        &mut k,
        "4e-5 high",
        &thicker.regions(),
        Z_AXIS,
        0.0,
        TAU,
        strict,
    );
    assert_eq!(kept.misses, Vec::<String>::new());
}

/// The barrel seed 12889241229398968290 (#571) met last, its wall split at angle 0.
const SPLIT: Barrel = Barrel {
    c: -9.278263841598102,
    zc: -0.7396065344382875,
    r: 11.804666145939137,
    from: -0.21079533038032944,
    to: 0.21049785159075318,
    shift: TAU,
    split: true,
};

/// What it shrank to: 0.022 high.
const THIN: Barrel = whole(-0.5, 2.0, 0.0, 0.011096220659601431);

/// [`SPLIT`], its wall one arc.
const ONE: Barrel = Barrel {
    split: false,
    ..SPLIT
};

/// A ring whose rims are alike, so a seam on one's corner is on the other's too.
const RING: Barrel = whole(-0.5, 2.5, -0.5, 0.5);

/// Rings whose wall is a torus: its circle doesn't reach the axis, as the others' do.
const TORUS: Barrel = whole(3.0, 1.0, -0.6, 0.6);
const UNEVEN_TORUS: Barrel = whole(3.0, 1.0, -0.4, 0.7);

/// The volume of FreeCAD's result, or the code Silico refuses it with, empty or invalid.
type Freecads = Result<f64, ErrorCode>;
const EMPTY: Freecads = Err(ErrorCode::KernelFailed);
const INVALID: Freecads = Err(ErrorCode::InvalidResult);

/// Barrels turned whole from where their seam meets the section, the face y = Y0 or y = 0 of
/// the box they're cut by, and the volumes FreeCAD 1.1.3's `-1.0` cut, common, and fuse of each
/// with it have. The two about y = 0 are cut in half, their seams a hair off the face; the last
/// nine's seams are exactly on a corner. With no fuzzy value FreeCAD's are right, but for the
/// last's common, 2.3e-5 of it off.
///
/// By hand, about Y0, SPLIT's and ONE's cut and common are 45.6882482 and 31.2143836, THIN's
/// 0.0550003631 and 0.0321387780, RING's 12.0769994 and 7.6576583, and TORUS's 29.1849968 and
/// 22.4617448; in half, SPLIT's are 38.4513159 and RING's 9.8673289. So the third row's cut and
/// each of RING's removes nothing; a cut of THIN's is 4% short, and a common 23%. A fuse of
/// SPLIT's or RING's is both solids whole, overlapping, or, of the halves, the box alone, as
/// three of THIN's are; another of THIN's is 0.0034 short. Of UNEVEN_TORUS only the fuses are
/// off, 3.9e-4 for a corner on the box's face. A miss here towards the value by hand is OCCT
/// mended, not Silico broken.
const SEAMS: [(Barrel, f64, f64, [Freecads; 3]); 19] = [
    (
        SPLIT,
        2.618017445836063,
        Y0,
        [
            Ok(45.688307843697956),
            Ok(31.2143514466162),
            Ok(21029.363491758922),
        ],
    ),
    (
        THIN,
        2.618017445836063,
        Y0,
        [
            Ok(0.05500062626299594),
            Ok(0.032138590109000845),
            Ok(2371.0693530795347),
        ],
    ),
    (
        SPLIT,
        2.9190090845543235,
        Y0,
        [Ok(76.90263182303919), EMPTY, Ok(21060.577824258668)],
    ),
    (ONE, 0.22247869149459715, Y0, [INVALID, INVALID, INVALID]),
    (ONE, 0.1992618307213521, Y0, [INVALID, INVALID, INVALID]),
    (
        THIN,
        2.8017539808770824,
        Y0,
        [EMPTY, Ok(0.024617141743399667), Ok(2371.0144072310654)],
    ),
    (
        THIN,
        0.3398641693873773,
        Y0,
        [Ok(0.052737054053656966), EMPTY, Ok(2371.0659625692824)],
    ),
    (
        TORUS,
        0.1310706345961507,
        Y0,
        [
            Ok(29.165338570976157),
            Ok(22.4618392681159),
            Ok(47434.6033910311),
        ],
    ),
    (
        SPLIT,
        3.141627383184047,
        0.0,
        [EMPTY, Ok(38.451201634632284), Ok(21599.252327667607)],
    ),
    (
        RING,
        2.465728127893204e-5,
        0.0,
        [Ok(19.73465783439473), EMPTY, Ok(7645.824413220052)],
    ),
    (
        UNEVEN_TORUS,
        0.1253278311680654,
        Y0,
        [
            Ok(26.714416461657652),
            Ok(20.560672239118922),
            Ok(47317.57203697583),
        ],
    ),
    (
        UNEVEN_TORUS,
        3.0162648224217277,
        Y0,
        [
            Ok(26.71441678792772),
            Ok(20.560672614617545),
            Ok(47317.57203748626),
        ],
    ),
    (
        SPLIT,
        2.942367480629236,
        Y0,
        [
            Ok(45.688248651893815),
            Ok(31.214321340260323),
            Ok(21029.36344105565),
        ],
    ),
    (
        RING,
        0.299630282886573,
        Y0,
        [Ok(19.73465765807299), EMPTY, Ok(7357.519706236146)],
    ),
    (
        RING,
        2.84196237070322,
        Y0,
        [Ok(19.73465785545282), EMPTY, Ok(7357.519706400111)],
    ),
    (
        THIN,
        0.3398659327907121,
        Y0,
        [Ok(0.05500036310738489), EMPTY, Ok(2371.069352724064)],
    ),
    (
        THIN,
        2.8017267207990812,
        Y0,
        [Ok(0.0550003631082433), EMPTY, Ok(2371.0693527240655)],
    ),
    (
        THIN,
        0.3398369094541219,
        Y0,
        [EMPTY, Ok(0.032138778048036915), Ok(2371.01435235162)],
    ),
    (
        THIN,
        2.8017557441356713,
        Y0,
        [INVALID, EMPTY, Ok(2371.01435235162)],
    ),
];

#[test]
fn a_seam_that_meets_the_section_is_cut_as_freecad_cuts_it() {
    let mut k = kernel();
    let mut misses = Vec::new();
    for (barrel, start, face, freecads) in SEAMS {
        let regions = barrel.regions();
        let volume = by_hand(&regions, false, |r| PI * r * r);
        let solid = revolved(&mut k, &regions, Z_AXIS, start, TAU);
        let block = slab_of(&mut k, barrel.half(), face, barrel.half());
        for (op, freecads) in [BooleanOp::Cut, BooleanOp::Common, BooleanOp::Fuse]
            .into_iter()
            .zip(freecads)
        {
            let got = match k.boolean(op, &solid, &block) {
                Ok(built) => Ok(k.summarize(&built.shape).unwrap().volume),
                Err(e) => Err(e.code()),
            };
            let as_freecads = match (&got, &freecads) {
                // FreeCAD's default integration is off by up to 6e-8 of the barrel here.
                (Ok(got), Ok(freecads)) => (got - freecads).abs() <= 1e-7 * volume,
                (got, freecads) => got == freecads,
            };
            if !as_freecads {
                misses.push(format!(
                    "{barrel:?} from {start}, y = {face}, {op:?}: {got:?} for {freecads:?}"
                ));
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// What `barrel`'s cut, common, and fuse miss the values by hand by, turned whole from `start`:
/// no allowance for OCCT's reach but the fuse's where it's `open`, its corner on the box's face
/// ([`SEAMS`]' UNEVEN_TORUS).
fn strict_misses(k: &mut KernelWorker, barrel: Barrel, start: f64, open: bool) -> Vec<String> {
    let what = format!("{barrel:?} from {start}");
    let against = barrel.against(TAU);
    let mut outcome = outcome_against(k, &what, &barrel.regions(), Z_AXIS, start, TAU, against);
    let allowed: &[BooleanOp] = if open { &[BooleanOp::Fuse] } else { &[] };
    if outcome.excused != allowed {
        let excused = &outcome.excused;
        outcome.misses.push(format!("{what}: {excused:?} off"));
    }
    outcome.misses
}

#[test]
fn a_seam_a_hair_past_the_section_is_cut_as_by_hand() {
    let mut k = kernel();
    let (mut misses, mut held) = (Vec::new(), 0);
    for (barrel, open_at_widest) in [
        (SPLIT, false),
        (ONE, false),
        (THIN, false),
        (RING, false),
        (TORUS, false),
        (UNEVEN_TORUS, true),
    ] {
        for (n, radius) in barrel.circles().into_iter().rev().enumerate() {
            let crossing = libm::asin(Y0 / radius);
            let apart = 2.0 * libm::asin(1.02 * barrel.corner_reach(TAU) / radius);
            for start in [
                crossing - apart,
                crossing + apart,
                PI - crossing - apart,
                PI - crossing + apart,
            ] {
                // Two circles can be nearly one, so a seam past one can meet the section at
                // the other.
                if barrel.seam_meets_the_section(start) {
                    continue;
                }
                held += 1;
                let open = open_at_widest && n == 0;
                misses.extend(strict_misses(&mut k, barrel, start, open));
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    assert_eq!(held, 72, "of 84 seams");
}

#[test]
fn a_seam_exactly_on_the_section_is_cut_as_by_hand_but_where_freecads_isnt() {
    // Each barrel's crossings, from its least circle to its greatest, the right one before the
    // left, but for those OCCT gets wrong, by their places, each in [`SEAMS`]: SPLIT's widest's
    // left, and THIN's and RING's rims. UNEVEN_TORUS's widest have only their fuse open. ONE's
    // widest's left, off by 1.6e-7, is held with the rest.
    let mut k = kernel();
    let mut misses = Vec::new();
    for (barrel, wrong, open) in [
        (SPLIT, 7..8, 0..0),
        (ONE, 0..0, 0..0),
        (THIN, 2..6, 0..0),
        (RING, 2..4, 0..0),
        (TORUS, 0..0, 0..0),
        (UNEVEN_TORUS, 0..0, 6..8),
    ] {
        let starts = barrel.circles().into_iter().flat_map(|radius| {
            let crossing = libm::asin(Y0 / radius);
            [crossing, PI - crossing]
        });
        for (n, start) in starts.enumerate() {
            assert!(barrel.seam_meets_the_section(start), "{barrel:?}");
            if !wrong.contains(&n) {
                misses.extend(strict_misses(&mut k, barrel, start, open.contains(&n)));
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn a_barrel_cut_in_half_along_or_across_its_seam_is_cut_as_by_hand() {
    // The box beyond y = 0, through the axis: the seam in its face, from either side, and
    // square to it.
    let mut k = kernel();
    let mut misses = Vec::new();
    for barrel in [SPLIT, ONE, THIN, RING, TORUS] {
        let regions = barrel.regions();
        let half = barrel.half();
        let half_volume = by_hand(&regions, false, |r| PI / 2.0 * r * r);
        for start in [0.0, PI, FRAC_PI_2] {
            let solid = revolved(&mut k, &regions, Z_AXIS, start, TAU);
            let block = slab_of(&mut k, half, 0.0, half);
            for (op, want, within) in [
                (BooleanOp::Cut, half_volume, 1e-9),
                (BooleanOp::Common, half_volume, 1e-9),
                (
                    BooleanOp::Fuse,
                    4.0 * half * half * half + half_volume,
                    1e-8,
                ),
            ] {
                let result = k.boolean(op, &solid, &block).unwrap().shape;
                let got = k.summarize(&result).unwrap().volume;
                if (got - want).abs() > within * half_volume {
                    misses.push(format!("{barrel:?} from {start}, {op:?}: {got} for {want}"));
                }
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// Temporary, never merged: each of SEAMS' results beside FreeCAD's and the value by hand.
#[test]
fn probe_the_seams_beside_their_values_by_hand() {
    let over = |rho: f64, face: f64| {
        if rho <= face {
            0.0
        } else if rho <= -face {
            PI * rho * rho
        } else {
            rho * rho * libm::acos(face / rho) - face * libm::sqrt(rho * rho - face * face)
        }
    };
    let mut k = kernel();
    for (n, (barrel, start, face, freecads)) in SEAMS.into_iter().enumerate() {
        let regions = barrel.regions();
        let whole = by_hand(&regions, false, |r| PI * r * r);
        let taken = by_hand(&regions, false, |r| over(r, face));
        let half = barrel.half();
        let slab = 4.0 * half * half * (half - face);
        let solid = revolved(&mut k, &regions, Z_AXIS, start, TAU);
        let block = slab_of(&mut k, half, face, half);
        for ((op, freecads), hand) in [BooleanOp::Cut, BooleanOp::Common, BooleanOp::Fuse]
            .into_iter()
            .zip(freecads)
            .zip([whole - taken, taken, slab + whole - taken])
        {
            let got = match k.boolean(op, &solid, &block) {
                Ok(built) => Ok(k.summarize(&built.shape).unwrap().volume),
                Err(e) => Err(e.code()),
            };
            println!("SEAMROW {n} {op:?} got {got:?} freecad {freecads:?} hand {hand:?} whole {whole:?} face {face:?} start {start:?}");
        }
    }
}
