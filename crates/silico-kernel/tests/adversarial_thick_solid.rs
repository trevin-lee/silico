//! break-it: the kernel's thick solid (`Op::ThickSolid`, docs/ports/shell.md, §7), end to
//! end on the real kernel: curved faces whose offset passes a centre of curvature where the
//! check once took one point (a frustum toward its top, a pointed cone at its apex), a
//! wall a hair past a cylinder's axis, a sphere's pole, a hole's concave floor edge either
//! join, a fillet offset to radius 0, a solid with a void, a compound of a solid and a loose
//! face, thicknesses at the check's edges, the input's bytes and the result's across calls,
//! and the fake kernel's refusals beside the real one's. Every expected volume is by hand
//! (worked in each test); a refusal is a pass only as structured data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::time::{Duration, Instant};

use super::close::assert_close;
use super::cube_elements::cube;
use super::face_where::face_where;
use super::kernel::kernel;
use super::numbers::relative_error;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    Blob, BooleanOp, Kernel, KernelRequest, Primitive, ShapeData, Surface, ThickJoin,
};
use silico_core::{Error, ErrorCode};
use silico_kernel::{
    Built, Curve, FaceRegions, KernelError, MAX_LENGTH, Region, Shape, SketchPlane, boolean,
    cone_distance, cone_face_distance, describe_whole, from_text_brep, make, offset_distance,
    summarize, thick_solid, to_brep, translate,
};
use silico_protocol::{LooseElements, Operation, Refusal};

/// The relative precision a volume by hand is held to: the summary integrates to 1e-9, and
/// every break this file looks for is thousands of times that.
const PRECISE: f64 = 1e-8;

const JOINS: [ThickJoin; 2] = [ThickJoin::Arc, ThickJoin::Intersection];

fn squared(x: f64) -> f64 {
    x * x
}

fn cubed(x: f64) -> f64 {
    x * x * x
}

fn cone(radius1: f64, radius2: f64, height: f64) -> Shape {
    make(&Primitive::Cone {
        radius1,
        radius2,
        height,
    })
    .unwrap()
}

fn cylinder(radius: f64, height: f64) -> Shape {
    make(&Primitive::Cylinder { radius, height }).unwrap()
}

/// What's wrong with a thick solid that should be `volume` by hand (valid, one solid, its
/// history consistent) or refused as data: `None` when it's either.
fn wrong(what: &str, made: Result<Built, KernelError>, volume: f64) -> Option<String> {
    match made {
        Ok(built) => {
            let s = summarize(&built.shape).unwrap();
            if !s.valid {
                return Some(format!("{what}: built, and invalid"));
            }
            if relative_error(s.volume, volume) > PRECISE {
                return Some(format!(
                    "{what}: built, valid, volume {} where by hand it's {volume} ({} off)",
                    s.volume,
                    s.volume - volume
                ));
            }
            if built.history.result.solids != 1 {
                return Some(format!("{what}: {} solids", built.history.result.solids));
            }
            built
                .history
                .validate(1)
                .err()
                .map(|e| format!("{what}: history: {e}"))
        }
        Err(e) => unstructured(what, e.refusal()),
    }
}

/// What's wrong with a refusal: OCCT's words for another operation.
fn unstructured(what: &str, refusal: &Refusal) -> Option<String> {
    match refusal {
        Refusal::Occt { operation, .. } if *operation != Operation::ThickSolid => Some(format!(
            "{what}: refused for another operation: {refusal:?}"
        )),
        _ => None,
    }
}

/// What's wrong with a thick solid that must be refused, as data.
fn not_refused(what: &str, made: Result<Built, KernelError>) -> Option<String> {
    match made {
        Ok(built) => {
            let s = summarize(&built.shape).unwrap();
            Some(format!(
                "{what}: built, valid {}, volume {}, {} faces, {} solids",
                s.valid, s.volume, s.faces, built.history.result.solids
            ))
        }
        Err(e) => unstructured(what, e.refusal()),
    }
}

/// Asserts `made` is refused as an offset off its face: the side, `Face1`, alone, its offset
/// found `distance` from it (to 1e-6), or unmeasured (`None`, not a number), at `thickness`.
fn assert_offsets_off(
    what: &str,
    made: Result<Built, KernelError>,
    distance: Option<f64>,
    thickness: f64,
) {
    let refusal = match made {
        Ok(_) => panic!("{what}: built"),
        Err(e) => e.refusal().clone(),
    };
    let Refusal::OffsetsOff {
        offsets,
        thickness: refused_at,
    } = &refusal
    else {
        panic!("{what}: {refusal:?}");
    };
    assert_eq!(*refused_at, thickness, "{what}");
    assert_eq!(offsets.len(), 1, "{what}: {offsets:?}");
    assert_eq!(offsets[0].face, 1, "{what}: {offsets:?}");
    match distance {
        Some(d) => assert!(
            (offsets[0].distance - d).abs() < 1e-6,
            "{what}: {offsets:?}"
        ),
        None => assert!(offsets[0].distance.is_nan(), "{what}: {offsets:?}"),
    }
}

/// What's wrong with a thick solid that must be built with `counts` faces, edges, and
/// vertices: refused, or built with others.
fn counted(what: &str, made: &Result<Built, KernelError>, counts: [u32; 3]) -> Option<String> {
    match made {
        Ok(built) => {
            let s = summarize(&built.shape).unwrap();
            let got = [s.faces, s.edges, s.vertices];
            (got != counts).then(|| format!("{what}: {got:?}, not {counts:?}"))
        }
        Err(e) => Some(format!("{what}: refused: {}", e.message())),
    }
}

/// Fails listing every problem found, so one run says every case.
fn assert_none(problems: Vec<Option<String>>) {
    let problems: Vec<String> = problems.into_iter().flatten().collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The cavity a cone's side leaves offset `t` into the material: the side's line is
/// r = `radius` − `slope` z from its base at z = 0, so the offset side is the same cone
/// shifted in by t √(1 + slope²) across, a cone of base radius R′ and height R′ / slope.
fn cone_cavity(radius: f64, slope: f64, t: f64) -> f64 {
    let base = radius - t * (1.0 + slope * slope).sqrt();
    PI * base * base * (base / slope) / 3.0
}

/// The number of `shape`'s one planar face.
fn the_plane(shape: &Shape) -> u32 {
    let d = describe_whole(shape).unwrap();
    let planes: Vec<u32> = (1u32..)
        .zip(&d.faces)
        .filter(|(_, f)| matches!(f.surface, Surface::Plane { .. }))
        .map(|(n, _)| n)
        .collect();
    assert_eq!(planes.len(), 1, "{planes:?}");
    planes[0]
}

// ---- Curvature passed where a check of one point wouldn't look ----

// The check of an offset face once measured one point, the middle of its UV bounds; it now
// measures its edges too (on the face's own surface), which reach where it's off. A frustum's
// side curves more toward its small end: r 5 at the base, r 1 at the top, 10 tall, its
// base removed and 2 inward. At the side's middle (r 3) the curvature radius is
// 3 √1.16 = 3.23, so the offset there lies 2 from the side; at the top (1.08) it passes
// the cone's apex. By hand the wall is everything within 2 of the side or the top: the
// cavity is the cone shifted in by 2 √1.16 = 2.154 across, apex at z = 7.115, below the
// top's offset at z = 8, so the top's offset isn't in it at all. The frustum is
// 10π (25 + 5 + 1) / 3, so the shell 264.285985.
//
// Broke, as break-it found it (fixed since): OCCT offsets the side through its apex and on up the
// cone's other nappe to the top's offset at z = 8, a second cavity π 0.354² 0.885 / 3 = 0.1162 mm³,
// and calls the solid valid: 264.169781 either join, as FreeCAD 1.1.3's makeThickness gives it. The
// middle of the side's offset lies 2 from the side, so the check passes it.
//
// Pinned (the M6 review's low): FreeCAD 1.1.3's makeThickness builds the wrong solid,
// 264.169781 with either join (talos, 2026-12-18), so Silico's outcome is the refusal, its
// side's offset found 1.342516 from the side, not 2: never a built solid, never the wrong one.
// By hand: the side's line is r = 5 − 0.4 z, the cone's apex at z = 12.5; offset 2 inward,
// its apex at 12.5 − 5 √1.16 = 7.114835, and its other nappe meets the top's offset, z = 8,
// in a circle r 0.4 (8 − 7.114835) = 0.354066, which lies (5 − 3.2 − 0.354066) / √1.16 =
// 1.342516 from the side's line: the check measures the offset's top edge there.
#[test]
fn a_frustum_offset_past_its_apex_toward_its_small_end_is_refused_naming_its_side() {
    let frustum = cone(5.0, 1.0, 10.0);
    let base = face_where(&frustum, |p| p[2].abs() <= 1e-9);
    // The volume by hand, which FreeCAD misses by 0.1162: the refusal is right.
    let volume = 10.0 * PI * 31.0 / 3.0 - cone_cavity(5.0, 0.4, 2.0);
    assert!((volume - 264.285985).abs() < 1e-6, "{volume}");
    for join in JOINS {
        assert_offsets_off(
            &format!("frustum, {join:?}"),
            thick_solid(&frustum, &[base], -2.0, join),
            Some(1.342516),
            2.0,
        );
    }
}

// A pointed cone, r 5 and 10 tall, its base removed and 1 inward: the side's curvature
// radius goes to 0 at the apex, so every inward offset passes it there. By hand the cavity
// is the cone shifted in by √1.25 across, apex at z = 7.76: a cone of the same angle, its
// height 10 − t√5, so the shell is 250π/3 − π(10 − t√5)³/12, 139.277466 at 1 and
// 261.491335 at 4 (the cavity vanishes at 2√5).
//
// #731: the offset's apex lies on the cone's axis, where OCCT's projection finds no foot (a
// whole circle of them), and was refused as unmeasured. The bridge works its distance in
// closed form, h sin α, the thickness. FreeCAD 1.1.3's makeThickness builds each, valid, its
// volume by hand, 3 faces, 6 edges, 4 vertices (talos, 2026-12-18), and so does Silico.
#[test]
fn a_pointed_cone_hollowed_inward_is_built_as_freecad_builds_it() {
    let pointed = cone(5.0, 0.0, 10.0);
    let base = face_where(&pointed, |p| p[2].abs() <= 1e-9);
    let shell = |t: f64| 250.0 * PI / 3.0 - PI * cubed(10.0 - t * 5f64.sqrt()) / 12.0;
    assert!((shell(1.0) - 139.277466).abs() < 1e-6);
    assert!((shell(4.0) - 261.491335).abs() < 1e-6);
    // The cavity as the frustum's helper has it, worked the other way.
    assert!((shell(1.0) - (250.0 * PI / 3.0 - cone_cavity(5.0, 0.5, 1.0))).abs() < 1e-9);
    let mut problems = Vec::new();
    for t in [1.0, 4.0] {
        for join in JOINS {
            let what = format!("pointed cone {t} inward, {join:?}");
            let made = thick_solid(&pointed, &[base], -t, join);
            problems.push(counted(&what, &made, [3, 6, 4]));
            problems.push(wrong(&what, made, shell(t)));
        }
    }
    assert_none(problems);
}

// The same cone 1 outward. Half-angle α, tan α = 0.5. The offset side is a cone of the same
// angle, its apex t / sin α above the apex, its base r 5 + t / cos α at z = 0.
// Intersection: that whole cone, less the solid. Arc: a ball r t on the apex, tangent to
// the offset side along a circle t cos α across at z = h + t sin α: the offset cone less
// its tip above that circle, plus the ball's cap above it, t (1 − sin α) high.
//
// #731: FreeCAD 1.1.3's makeThickness builds both, valid, each its volume by hand
// (217.101752 arc, 4 faces, 8 edges, 5 vertices; 217.817283 intersection, 3, 6, 4; talos,
// 2026-12-18). The intersection's offset apex lies on the axis past the cone's apex, its
// foot the apex, the nappe's end, √5 from it: further than the thickness, so not off.
#[test]
fn a_pointed_cone_thickened_outward_is_built_as_freecad_builds_it_with_either_join() {
    let (r, h, t) = (5.0f64, 10.0f64, 1.0f64);
    let alpha = libm::atan(r / h);
    let apex = h + t / libm::sin(alpha);
    let wide = r + t / libm::cos(alpha);
    let offset_cone = PI * wide * wide * apex / 3.0;
    let solid = PI * r * r * h / 3.0;
    let tip_height = t * libm::cos(alpha) * libm::cos(alpha) / libm::sin(alpha);
    let tip = PI * squared(t * libm::cos(alpha)) * tip_height / 3.0;
    let k = t * (1.0 - libm::sin(alpha));
    let cap = PI * k * k * (3.0 * t - k) / 3.0;
    let pointed = cone(r, 0.0, h);
    let base = face_where(&pointed, |p| p[2].abs() <= 1e-9);
    // Ruling's form: π(10 + √5)³/12 − 250π/3.
    assert!(
        (offset_cone - solid - (PI * cubed(10.0 + 5f64.sqrt()) / 12.0 - 250.0 * PI / 3.0)).abs()
            < 1e-9
    );
    assert!((offset_cone - solid - 217.817283).abs() < 1e-6);
    assert!((offset_cone - tip + cap - solid - 217.101752).abs() < 1e-6);
    let arc = thick_solid(&pointed, &[base], t, ThickJoin::Arc);
    let intersection = thick_solid(&pointed, &[base], t, ThickJoin::Intersection);
    assert_none(vec![
        counted("pointed cone outward, arc", &arc, [4, 8, 5]),
        wrong(
            "pointed cone outward, arc",
            arc,
            offset_cone - tip + cap - solid,
        ),
        counted(
            "pointed cone outward, intersection",
            &intersection,
            [3, 6, 4],
        ),
        wrong(
            "pointed cone outward, intersection",
            intersection,
            offset_cone - solid,
        ),
    ]);
}

// The bridge's closed form for a point without a foot on a cone's nappe (#731), by hand. With
// sin α = 0.6 and cos α = 0.8 (a cone whose side rises 4 for every 3 out), a point ρ from the
// axis and h along it from the apex into the nappe: s = 0.6 ρ + 0.8 h; for s > 0 the distance
// is |0.8 ρ − 0.6 h| to a foot on the nappe; otherwise √(ρ² + h²) to the apex.
#[test]
fn a_point_without_a_foot_on_a_cones_nappe_is_measured_in_closed_form() {
    let (sin, cos) = (0.6, 0.8);
    let cases = [
        // On the axis inside the nappe, an inward offset's apex: a circle of feet, h sin α.
        ((0.0, 5.0), (3.0, false)),
        // On the axis past the apex, an outward offset's: the apex, h away.
        ((0.0, -5.0), (5.0, true)),
        // On the nappe itself, ρ = 0.75 h.
        ((3.0, 4.0), (0.0, false)),
        // Off the axis inside: ρ 4, h 3, s = 4.8, |3.2 − 1.8| = 1.4.
        ((4.0, 3.0), (1.4, false)),
        // Off the axis past the apex, where the nappe's line would be nearer (4.8): the apex, 5.
        ((3.0, -4.0), (5.0, true)),
        // On the normal to the nappe at the apex (s = 0 exactly): the apex, 1, where the line
        // reads 1 too.
        ((0.8, -0.6), (1.0, true)),
    ];
    let mut wrong = Vec::new();
    for ((rho, h), (distance, at_apex)) in cases {
        let got = cone_distance(rho, h, sin, cos);
        if (got.0 - distance).abs() > 1e-12 || got.1 != at_apex {
            wrong.push(format!(
                "ρ {rho}, h {h}: {got:?}, not ({distance}, {at_apex})"
            ));
        }
    }
    // A point not a number reads not a number on the nappe: unmeasured, not past an end.
    let unmeasured = cone_distance(f64::NAN, 1.0, sin, cos);
    if !unmeasured.0.is_nan() || unmeasured.1 {
        wrong.push(format!("a point not a number: {unmeasured:?}"));
    }
    // The pointed cone's own half-angle, tan α = 0.5: its inward apex at 1, h = √5, reads 1;
    // its outward apex, h = −√5, reads √5 at the apex.
    let (sin, cos) = (libm::sin(libm::atan(0.5)), libm::cos(libm::atan(0.5)));
    let inward = cone_distance(0.0, 5f64.sqrt(), sin, cos);
    let outward = cone_distance(0.0, -(5f64.sqrt()), sin, cos);
    if (inward.0 - 1.0).abs() > 1e-12 || inward.1 {
        wrong.push(format!("the inward apex: {inward:?}"));
    }
    if (outward.0 - 5f64.sqrt()).abs() > 1e-12 || !outward.1 {
        wrong.push(format!("the outward apex: {outward:?}"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The number of `shape`'s one conical face.
fn the_cone(shape: &Shape) -> u32 {
    let d = describe_whole(shape).unwrap();
    let cones: Vec<u32> = (1u32..)
        .zip(&d.faces)
        .filter(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
        .map(|(n, _)| n)
        .collect();
    assert_eq!(cones.len(), 1, "{cones:?}");
    cones[0]
}

// The closed form on a cone's own face, by hand: h is measured from the apex into the nappe
// the face lies on, whichever way the cone's axis points. A cone r 5 at its base, z = 0, to a
// point at z = 10 (tan α = 0.5, sin α = 1/√5): on the axis √5 below the apex, h = √5, 1 from
// the nappe; √5 above it, past the apex, √5 from it. The same cone upside down, its point at
// z = 0: 5 above it, √5 from the nappe; 2 below it, 2 from the apex. A frustum r 5 to 1, 10
// tall, its apex at z = 12.5 (tan α = 0.4): 5 below the apex, 5 sin α = 2/√1.16; 1 above it, 1.
#[test]
fn a_point_on_a_cones_axis_is_measured_from_the_apex_into_its_faces_own_nappe() {
    let root5 = 5f64.sqrt();
    let mut wrong = Vec::new();
    for (what, shape, cases) in [
        (
            "the pointed cone",
            cone(5.0, 0.0, 10.0),
            vec![
                ([0.0, 0.0, 10.0 - root5], (1.0, false)),
                ([0.0, 0.0, 10.0 + root5], (root5, true)),
            ],
        ),
        (
            "the cone upside down",
            cone(0.0, 5.0, 10.0),
            vec![
                ([0.0, 0.0, 5.0], (root5, false)),
                ([0.0, 0.0, -2.0], (2.0, true)),
            ],
        ),
        (
            "the frustum",
            cone(5.0, 1.0, 10.0),
            vec![
                ([0.0, 0.0, 7.5], (2.0 / 1.16f64.sqrt(), false)),
                ([0.0, 0.0, 13.5], (1.0, true)),
            ],
        ),
    ] {
        let face = the_cone(&shape);
        for (point, (distance, at_apex)) in cases {
            let got = cone_face_distance(&shape, face, point).unwrap();
            if (got.0 - distance).abs() > 1e-9 || got.1 != at_apex {
                wrong.push(format!(
                    "{what} at {point:?}: {got:?}, not ({distance}, {at_apex})"
                ));
            }
        }
    }
    // Off the axis, in two directions about it, on the pointed cone (apex z = 10, the nappe
    // below it): ρ 3, h 4, s = 11/√5, |3 · 2 − 4 · 1|/√5 = 2/√5 to the nappe; ρ 2, h −3,
    // s = −4/√5, the apex √13 away.
    let pointed = cone(5.0, 0.0, 10.0);
    let face = the_cone(&pointed);
    for (point, (distance, at_apex)) in [
        ([3.0, 0.0, 6.0], (2.0 / root5, false)),
        ([0.0, -3.0, 6.0], (2.0 / root5, false)),
        ([0.0, 2.0, 13.0], (13f64.sqrt(), true)),
        ([-2.0, 0.0, 13.0], (13f64.sqrt(), true)),
    ] {
        let got = cone_face_distance(&pointed, face, point).unwrap();
        if (got.0 - distance).abs() > 1e-9 || got.1 != at_apex {
            wrong.push(format!(
                "the pointed cone at {point:?}: {got:?}, not ({distance}, {at_apex})"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // No such face, or a face that isn't a cone: refused, not read.
    let pointed = cone(5.0, 0.0, 10.0);
    let plane = face_where(&pointed, |p| p[2].abs() <= 1e-9);
    assert!(cone_face_distance(&pointed, 0, [0.0; 3]).is_err());
    assert!(cone_face_distance(&pointed, 3, [0.0; 3]).is_err());
    assert!(cone_face_distance(&pointed, plane, [0.0; 3]).is_err());
}

// The offset check reads a point without a foot on a cone in closed form, as an offset off its
// face or past its end. Faces made by hand, taken as offsets of the pointed cone's side (apex
// z = 10, the nappe below it, sin α = 1/√5): a disc r 3√5/2 at z = 10 − 2√5, whose centre,
// the middle of its UV bounds, lies on the axis 2√5 into the nappe, 2√5 sin α = 2 from it, no
// foot found; its edge's points 1 from it, s = 1.5 + 4 > 0, |3 − 2| = 1. Read at thickness 1:
// off, 2, nothing past the end. And a disc r 4 at z = 13, 3 past the apex: its centre the
// apex 3 away, its edge's points the apex 5 away (s = (4 − 6)/√5 < 0). Read at 4: every
// point past the end, the nearest 3, nearer than the thickness, so off.
#[test]
fn a_point_without_a_foot_on_a_cone_is_read_in_closed_form_by_the_offset_check() {
    let pointed = cone(5.0, 0.0, 10.0);
    let side = the_cone(&pointed);
    let root5 = 5f64.sqrt();
    let height = 10.0 - 2.0 * root5;
    let inside = cylinder(1.5 * root5, height);
    let inside_top = face_where(&inside, |p| (p[2] - height).abs() <= 1e-9);
    let (distance, nearest_past_end, samples, past_end) =
        offset_distance(&pointed, side, &inside, inside_top, 1.0).unwrap();
    assert!((distance - 2.0).abs() < 1e-9, "{distance}");
    assert_eq!(nearest_past_end, f64::INFINITY);
    assert!(samples >= 4, "{samples}");
    assert_eq!(past_end, 0);
    let above = cylinder(4.0, 13.0);
    let above_top = face_where(&above, |p| (p[2] - 13.0).abs() <= 1e-9);
    let (distance, nearest_past_end, samples, past_end) =
        offset_distance(&pointed, side, &above, above_top, 4.0).unwrap();
    assert_eq!(distance, 4.0, "none read on the nappe");
    assert!((nearest_past_end - 3.0).abs() < 1e-9, "{nearest_past_end}");
    assert_eq!(past_end, samples);
    // No such face on either: refused.
    assert!(offset_distance(&pointed, 3, &above, above_top, 4.0).is_err());
    assert!(offset_distance(&pointed, side, &above, 0, 4.0).is_err());
}

// The same cone 5 inward, past 2√5 = 4.472136, where the cavity vanishes: by hand nothing is
// hollowed (and so from 4.47215 on, its protrusion over 3e-5). FreeCAD 1.1.3's makeThickness (talos, 2026-12-18) builds the arc join's valid, 3
// faces, 6 edges, 4 vertices, at 262.143801, more than the cone's 250π/3 = 261.799388 (OCCT's
// wrong result), and gives the cone back unchanged, 261.799388, 2 faces, 3 edges, 2 vertices,
// with the intersection join. Silico refuses the first as invalid, an inward wall holding no
// less than its base (#731), and the second as nothing offset. Just short of it, 4 inward,
// both are built: 250π/3 − π(5 − 2√5)²(10 − 4√5)/3 = 261.491335.
#[test]
fn a_pointed_cone_shelled_past_where_its_cavity_vanishes_is_refused() {
    let pointed = cone(5.0, 0.0, 10.0);
    let base = face_where(&pointed, |p| p[2].abs() <= 1e-9);
    let cone_volume = 250.0 * PI / 3.0;
    assert!((cone_volume - 261.799388).abs() < 1e-6);
    let four =
        cone_volume - PI * squared(5.0 - 2.0 * 5f64.sqrt()) * (10.0 - 4.0 * 5f64.sqrt()) / 3.0;
    assert!((four - 261.491335).abs() < 1e-6);
    let mut problems = Vec::new();
    // The protrusion past 2√5, from FreeCAD's 1.500e-4 over the cone at 4.4722 (Silico's
    // 3.289e-5 at 4.47215, far past the precise measure's 1e-9 of it) to 0.344 at 5: each
    // measured precisely (the quick measure settles nothing within 0.052 of the cone, 1e-5 of
    // its box's diagonal cubed) and refused.
    for t in [4.47215, 4.4722, 4.5, 5.0] {
        match thick_solid(&pointed, &[base], -t, ThickJoin::Arc) {
            Err(e)
                if *e.refusal()
                    == (Refusal::ResultInvalid {
                        operation: Operation::ThickSolid,
                        edges: Vec::new(),
                    }) => {}
            Err(e) => problems.push(Some(format!("{t} inward, arc: refused otherwise: {e:?}"))),
            Ok(built) => problems.push(Some(format!(
                "{t} inward, arc: built, {}",
                summarize(&built.shape).unwrap().volume
            ))),
        }
    }
    match thick_solid(&pointed, &[base], -5.0, ThickJoin::Intersection) {
        Err(e) if *e.refusal() == Refusal::NothingOffset => {}
        Err(e) => problems.push(Some(format!(
            "5 inward, intersection: refused otherwise: {e:?}"
        ))),
        Ok(built) => problems.push(Some(format!(
            "5 inward, intersection: built, {}",
            summarize(&built.shape).unwrap().volume
        ))),
    }
    for join in JOINS {
        let what = format!("pointed cone 4 inward, {join:?}");
        let made = thick_solid(&pointed, &[base], -4.0, join);
        problems.push(counted(&what, &made, [3, 6, 4]));
        problems.push(wrong(&what, made, four));
    }
    assert_none(problems);
}

// A curvature passed by less than the check's tolerance isn't seen by it (once 1e-6, now
// OCCT's 1e-7): a cylinder r 5 shelled 5 + 4e-7 inward has its side
// offset to r 4e-7 on the far side of the axis, 5 − 4e-7 from the side, 8e-7 short. By
// hand every point of the cylinder is within the thickness of its side, so nothing is
// hollowed: as the cube past its middle, it must be refused, never built with a pinhole.
//
// Broke, as break-it found it (fixed since): at 4e-7 past the axis OCCT builds it, valid, 5 faces,
// 250π to 1e-12 (FreeCAD 1.1.3's makeThickness too, at 4e-7 and 9e-7): a pinhole r 4e-7 turned
// through the axis, 8e-7 short of the thickness, under the check's then 1e-6. At 1e-7 it's refused
// (invalid, or nothing offset), and at 9e-7 the check catches it.
#[test]
fn a_cylinder_shelled_a_hair_past_its_axis_is_refused() {
    let c = cylinder(5.0, 10.0);
    let mut problems = Vec::new();
    for past in [1e-7, 4e-7, 9e-7] {
        for join in JOINS {
            problems.push(not_refused(
                &format!("cylinder at -(5 + {past}), {join:?}"),
                thick_solid(&c, &[2], -(5.0 + past), join),
            ));
        }
    }
    assert_none(problems);
}

// Short of the axis by as little: a cavity r 4e-7, 6 deep... less than OCCT's tolerance
// across is no hole, but one it can build must be the hand value: 250π − π r² (10 − t).
#[test]
fn a_cylinder_shelled_a_hair_short_of_its_axis_is_right_or_refused() {
    let c = cylinder(5.0, 10.0);
    let mut problems = Vec::new();
    for short in [4e-7, 1e-6, 1e-5] {
        let t = 5.0 - short;
        for join in JOINS {
            problems.push(wrong(
                &format!("cylinder at -{t}, {join:?}"),
                thick_solid(&c, &[2], -t, join),
                250.0 * PI - PI * short * short * (10.0 - t),
            ));
        }
    }
    assert_none(problems);
}

// ---- A sphere's pole ----

/// A ball r `radius` cut at z = 0, its upper half kept: the sphere's face, its pole at the
/// top, and the disc.
fn hemisphere(radius: f64) -> Shape {
    let ball = make(&Primitive::Sphere { radius }).unwrap();
    let side = 4.0 * radius;
    let below = make(&Primitive::Box {
        dx: side,
        dy: side,
        dz: side,
    })
    .unwrap();
    let below = translate(&below, [-2.0 * radius, -2.0 * radius, -side])
        .unwrap()
        .shape;
    boolean(BooleanOp::Cut, &ball, &below).unwrap().shape
}

// A hemisphere r 5, its disc removed: inward by t a cavity r 5 − t, outward a dome r 5 + t
// on the disc's plane (the side's one face meets no other kept face, so either join is the
// same): 2π/3 (R³ − r³) either way.
#[test]
fn a_hemisphere_through_its_pole_is_by_hand() {
    let dome = hemisphere(5.0);
    let disc = the_plane(&dome);
    let mut problems = Vec::new();
    for join in JOINS {
        for (t, outer, inner) in [(-1.0, 5.0, 4.0), (-4.9, 5.0, 0.1), (1.0, 6.0, 5.0)] {
            let what = format!("hemisphere at {t}, {join:?}");
            let made = thick_solid(&dome, &[disc], t, join);
            if made.is_err() {
                problems.push(Some(format!("{what}: refused")));
            }
            problems.push(wrong(
                &what,
                made,
                2.0 * PI / 3.0 * (cubed(outer) - cubed(inner)),
            ));
        }
    }
    assert_none(problems);
}

// Through the centre: at 5 the wall closes it, past it (6) the sphere's offset is r 1, 4
// from the side, not 6. Neither is a hollow.
#[test]
fn a_hemisphere_shelled_to_or_past_its_centre_is_refused() {
    let dome = hemisphere(5.0);
    let disc = the_plane(&dome);
    let mut problems = Vec::new();
    for join in JOINS {
        for t in [-5.0, -6.0] {
            problems.push(not_refused(
                &format!("hemisphere at {t}, {join:?}"),
                thick_solid(&dome, &[disc], t, join),
            ));
        }
    }
    assert_none(problems);
}

// A hemisphere a hundred metres across, 1 inward: the check measures at coordinates of
// 1e5 against a tolerance of 1e-7.
#[test]
fn a_large_hemisphere_is_by_hand() {
    let r = 1e5;
    let dome = hemisphere(r);
    let disc = the_plane(&dome);
    let made = thick_solid(&dome, &[disc], -1.0, ThickJoin::Arc);
    assert!(
        made.is_ok(),
        "refused: {:?}",
        made.err().map(|e| e.refusal().clone())
    );
    assert_none(vec![wrong(
        "hemisphere r 1e5",
        made,
        2.0 * PI / 3.0 * (cubed(r) - cubed(r - 1.0)),
    )]);
}

// ---- A concave edge either join ----

// A 20 cube with a blind hole r 2 up from its bottom to z = 10 at (10, 10), its x = 0 face
// removed and 2 inward. The hole's side and floor are kept, and their edge is concave, so
// offset into the material their offsets part: the arc joins them with a quarter torus,
// the intersection extends them to meet. By hand the cavity is the cube shrunk by 2 on
// five sides (18 × 16 × 16) less everything within 2 of the hole: a cylinder r 4 from z = 2
// to 10 (128π), and above it a disc r 2, 2 thick (8π), and the quarter torus, by Pappus
// 2π (2 + 8 / 3π) π = 4π² + 16π/3; with the intersection, a cylinder r 4 from z = 2 to 12
// (160π). The solid is 8,000 − 40π.
#[test]
fn a_blind_holes_floor_edge_is_by_hand_for_either_join() {
    let pin = translate(&cylinder(2.0, 11.0), [10.0, 10.0, -1.0])
        .unwrap()
        .shape;
    let drilled = boolean(BooleanOp::Cut, &cube(20.0), &pin).unwrap().shape;
    let side = face_where(&drilled, |p| p[0].abs() <= 1e-9);
    let solid = 8000.0 - 40.0 * PI;
    let arc = 4608.0 - (136.0 * PI + 4.0 * PI * PI + 16.0 * PI / 3.0);
    let sharp = 4608.0 - 160.0 * PI;
    let arced = thick_solid(&drilled, &[side], -2.0, ThickJoin::Arc);
    let sharped = thick_solid(&drilled, &[side], -2.0, ThickJoin::Intersection);
    assert!(arced.is_ok() && sharped.is_ok(), "refused");
    assert_none(vec![
        wrong("blind hole, arc", arced, solid - arc),
        wrong("blind hole, intersection", sharped, solid - sharp),
    ]);
}

// ---- A fillet offset to radius 0 ----

/// A 20 cube with its four bottom edges (box edges 4, 8, 9, and 11: common/box_edges.rs)
/// filleted r 3.
fn filleted_cube() -> Shape {
    silico_kernel::fillet(&cube(20.0), &[4, 8, 9, 11], 3.0)
        .unwrap()
        .shape
}

/// The filleted cube, its top removed and `t` inward (t ≤ 3): by hand the solid is 8,000
/// less (1 − π/4) r² L a fillet and back r³ (5/3 − π/2) at each of the four mitred corners
/// (r 3, L 20: 540 − 126π; FreeCAD 1.1.3's makeFillet measures 7,855.8406739909), and the
/// cavity the cube shrunk by t, its bottom edges rounded r 3 − t, L 20 − 2t.
fn filleted_shell(t: f64) -> f64 {
    let rounded = |r: f64, l: f64| {
        4.0 * (1.0 - PI / 4.0) * r * r * l - 4.0 * cubed(r) * (5.0 / 3.0 - PI / 2.0)
    };
    let solid = 8000.0 - rounded(3.0, 20.0);
    let side = 20.0 - 2.0 * t;
    let cavity = side * side * (20.0 - t) - rounded(3.0 - t, side);
    solid - cavity
}

#[test]
fn a_filleted_cube_shelled_up_to_its_fillets_radius_is_by_hand() {
    let c = filleted_cube();
    assert_close(
        "the filleted cube",
        summarize(&c).unwrap().volume,
        7855.8406739909,
        1e-9,
    );
    let top = face_where(&c, |p| (p[2] - 20.0).abs() <= 1e-9);
    let mut problems = Vec::new();
    // The port note's 3,261.19 at 2, and 2.5.
    for t in [2.0, 2.5] {
        let made = thick_solid(&c, &[top], -t, ThickJoin::Arc);
        assert!(made.is_ok(), "at -{t}: refused");
        problems.push(wrong(
            &format!("filleted cube at -{t}"),
            made,
            filleted_shell(t),
        ));
    }
    // At 3 the fillets' offsets are r 0: the cavity's bottom edges are sharp. (The
    // intersection join's is the next test's: OCCT doesn't return.)
    problems.push(wrong(
        "filleted cube at -3, arc",
        thick_solid(&c, &[top], -3.0, ThickJoin::Arc),
        filleted_shell(3.0),
    ));
    assert_none(problems);
}

// The intersection join at the fillets' radius: OCCT's offset never returns in process
// (past two minutes, printing "Cote PT2PT3 nul1" without end; FreeCAD 1.1.3's makeThickness
// hangs the same), where the arc join is refused at once (`UnknownError`). Through the
// worker it must end by the request's own limit, as a refusal or the worker stopped, and
// the next request must be answered.
#[test]
fn a_filleted_cube_shelled_to_its_fillets_radius_by_intersection_ends_in_time() {
    let c = filleted_cube();
    let top = face_where(&c, |p| (p[2] - 20.0).abs() <= 1e-9);
    let data = ShapeData::unchecked(Blob::inline(to_brep(&c).unwrap()));
    let limit = Duration::from_secs(10);
    let pool = silico_core::pool::KernelPool::start_on_demand(
        std::path::Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")),
        1,
    )
    .unwrap();
    let g = pool.generation();
    for t in [3.0, 3.0 - 1e-7] {
        let request = KernelRequest::thick_solid(&data, &[top], -t, ThickJoin::Intersection)
            .unwrap()
            .with_timeout(limit);
        let started = Instant::now();
        match result(pool.submit(g, request)) {
            Ok(built) => {
                let volume = result(pool.submit(g, KernelRequest::summarize(&built.shape)))
                    .unwrap()
                    .volume;
                assert_close(&format!("at -{t}"), volume, filleted_shell(t), PRECISE);
            }
            Err(e) => {
                let elapsed = started.elapsed();
                assert!(elapsed < 3 * limit, "at -{t}: {elapsed:?}");
                if e.code() == ErrorCode::WorkerTimeout {
                    assert!(e.suggestion().is_some(), "{e}");
                }
            }
        }
        // The pool's next request is answered, by a worker that replaced the stopped one.
        let (cube20, _, _) = cubes(&pool);
        let after = KernelRequest::thick_solid(&cube20, &[6], -2.0, ThickJoin::Arc).unwrap();
        assert!(result(pool.submit(g, after)).is_ok(), "after -{t}");
    }
}

// ---- Shapes that aren't a plain solid ----

// A 20 cube with a 4 cube void at its middle (8 to 12): one solid, two shells, 12 faces.
// Its top removed and 2 inward, the wall is everything within 2 of a kept face: the outer
// wall (3,392), and around the void a shell of its own, floating in the cavity. Two solids
// by hand, which a thick solid of one solid can't be: only a refusal is right.
#[test]
fn a_solid_with_a_void_is_refused() {
    let void = translate(&cube(4.0), [8.0, 8.0, 8.0]).unwrap().shape;
    let hollow = boolean(BooleanOp::Cut, &cube(20.0), &void).unwrap().shape;
    let top = face_where(&hollow, |p| (p[2] - 20.0).abs() <= 1e-9);
    assert_none(
        JOINS
            .iter()
            .map(|&join| {
                not_refused(
                    &format!("cube with a void, {join:?}"),
                    thick_solid(&hollow, &[top], -2.0, join),
                )
            })
            .collect(),
    );
}

/// A compound of a 20 cube and a loose 10 × 10 face at (100, 0, 0), Face7
/// (tests/fixtures/brep/box_and_loose_face.brep): one solid by count, seven faces.
fn box_and_loose_face() -> Shape {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/brep/box_and_loose_face.brep");
    from_text_brep(&std::fs::read(path).unwrap()).unwrap()
}

// The bridge hands OCCT the compound's solid alone, so a loose face "removed" removes none
// of the solid's, and OCCT's thick solid of no face is the cube offset, not hollowed
// (4,096, docs/ports/shell.md, §2), which Silico refuses when it's asked for.
//
// Broke, as break-it found it (fixed since): built, valid, 12 faces, volume 3,904 (8,000 − 16³),
// either join: the cube made a closed hollow, SolidWorks' shell of no face, which decision 4
// refuses ("a shell removes at least one face"); and the loose face is dropped from the result.
#[test]
fn a_loose_face_beside_the_solid_removed_is_refused() {
    let shape = box_and_loose_face();
    let d = describe_whole(&shape).unwrap();
    assert_eq!(d.faces.len(), 7);
    assert_eq!(
        d.faces[6].centroid,
        [105.0, 5.0, 0.0],
        "Face7 is the loose one"
    );
    let loose = 7;
    assert_none(
        JOINS
            .iter()
            .map(|&join| {
                not_refused(
                    &format!("the loose face, {join:?}"),
                    thick_solid(&shape, &[loose], -2.0, join),
                )
            })
            .collect(),
    );
}

// A shape with a face in no solid isn't one solid and nothing else, whatever faces are
// removed: every face of the cube (six of seven), or five of the cube's and the loose face,
// is refused as such, never offset with the loose face dropped (the kernel's rule since
// break-it found a loose face removed made the cube a closed hollow).
#[test]
fn a_loose_face_beside_the_solid_is_refused_whatever_is_removed() {
    let shape = box_and_loose_face();
    for faces in [vec![1, 2, 3, 4, 5, 6], vec![1, 2, 3, 4, 6, 7], vec![6]] {
        assert_eq!(
            thick_solid(&shape, &faces, -2.0, ThickJoin::Arc)
                .err()
                .map(|e| e.refusal().clone()),
            Some(Refusal::NotOneSolid {
                operation: Operation::ThickSolid,
                solids: 1,
                loose: LooseElements {
                    faces: 1,
                    edges: 4,
                    vertices: 4
                }
            }),
            "{faces:?}"
        );
    }
}

// ---- Thicknesses at the check's edges ----

// One ulp past the check's 1e-7 either way: OCCT's own tolerance is 1e-7 too, so it may
// refuse, but a wall it builds is 8,000 − (20 − 2t)²(20 − t) inward, or the arc's wall
// outward, abt + 2tc(a + b) + πt²((a + b)/2 + c) + 2πt³/3.
#[test]
fn a_thickness_an_ulp_past_the_tolerance_is_right_or_refused() {
    let c = cube(20.0);
    let t = 1e-7f64.next_up();
    let inward = 8000.0 - squared(20.0 - 2.0 * t) * (20.0 - t);
    let outward = 400.0 * t + 1600.0 * t + PI * t * t * 40.0 + 2.0 * PI * cubed(t) / 3.0;
    for join in JOINS {
        for (thickness, volume) in [(-t, inward), (t, outward)] {
            match thick_solid(&c, &[6], thickness, join) {
                Ok(built) => {
                    let s = summarize(&built.shape).unwrap();
                    assert!(s.valid, "{thickness} {join:?}: invalid");
                    assert!((s.volume - volume).abs() <= 1e-9, "{}", s.volume);
                }
                Err(e) => assert_none(vec![unstructured(
                    &format!("{thickness} {join:?}"),
                    e.refusal(),
                )]),
            }
        }
    }
}

// A kilometre each way, the most a thickness may be. Outward the intersection's wall is
// (a + 2t)² (c + t) − abc, the arc's as above; inward, past the middle, no wall.
#[test]
fn a_kilometre_wall_is_right_or_refused() {
    let c = cube(20.0);
    let t = MAX_LENGTH;
    let mut problems = vec![
        wrong(
            "a kilometre out, intersection",
            thick_solid(&c, &[6], t, ThickJoin::Intersection),
            squared(20.0 + 2.0 * t) * (20.0 + t) - 8000.0,
        ),
        wrong(
            "a kilometre out, arc",
            thick_solid(&c, &[6], t, ThickJoin::Arc),
            400.0 * t + 1600.0 * t + PI * t * t * 40.0 + 2.0 * PI * cubed(t) / 3.0,
        ),
    ];
    for join in JOINS {
        problems.push(not_refused(
            &format!("a kilometre in, {join:?}"),
            thick_solid(&c, &[6], -t, join),
        ));
    }
    assert_none(problems);
}

// ---- Bytes ----

// OCCT's makers can add curves to their input's edges (catalog: MakePrism, MakeRevol): the
// input's bytes must be the same after, and the same request on the same shape in one
// process the same bytes, an arc join's tubes and balls included.
//
// Broke, as break-it found it (fixed since): the input's bytes change (OCCT's offset adds to the
// input's shared topology), on each of the three.
#[test]
fn the_input_is_untouched_and_a_second_build_is_the_same_bytes() {
    let filleted = filleted_cube();
    let filleted_top = face_where(&filleted, |p| (p[2] - 20.0).abs() <= 1e-9);
    let mut problems = Vec::new();
    for (what, shape, face, t) in [
        ("the cube, 2 out", cube(20.0), 6, 2.0),
        ("the cylinder, 3 out", cylinder(5.0, 10.0), 2, 3.0),
        ("the filleted cube, 2 in", filleted, filleted_top, -2.0),
    ] {
        let before = to_brep(&shape).unwrap();
        let one = thick_solid(&shape, &[face], t, ThickJoin::Arc).unwrap();
        let after = to_brep(&shape).unwrap();
        if after != before {
            problems.push(Some(format!(
                "{what}: the input's bytes changed, {} to {}",
                before.len(),
                after.len()
            )));
        }
        let two = thick_solid(&shape, &[face], t, ThickJoin::Arc).unwrap();
        if to_brep(&one.shape).unwrap() != to_brep(&two.shape).unwrap() {
            problems.push(Some(format!("{what}: the second build's bytes differ")));
        }
        if one.history != two.history {
            problems.push(Some(format!("{what}: the second build's history differs")));
        }
    }
    assert_none(problems);
}

// ---- The fake beside the real kernel ----

fn result<T>(pending: silico_core::pool::Pending<T>) -> Result<T, Error> {
    pending
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no outcome within a minute"))
        .done()
        .expect("superseded")
}

/// A 20 cube, two prisms 2 tall of two squares apart (two solids on either kernel: the
/// fake's fuse always meets, so a fuse of cubes apart is one solid to it), and the squares'
/// faces (no solid), on `kernel`.
fn cubes<K: Kernel>(kernel: &K) -> (ShapeData, ShapeData, ShapeData) {
    let g = kernel.generation();
    let box20 = Primitive::Box {
        dx: 20.0,
        dy: 20.0,
        dz: 20.0,
    };
    let one = result(kernel.submit(g, KernelRequest::make(box20).unwrap())).unwrap();
    let square = |x: f64| {
        let c = [[x, 0.0], [x + 4.0, 0.0], [x + 4.0, 4.0], [x, 4.0]];
        Region {
            outer: (0..4)
                .map(|i| Curve::Line {
                    start: c[i],
                    end: c[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        }
    };
    let regions = FaceRegions {
        plane: SketchPlane::Xy,
        regions: vec![square(0.0), square(10.0)],
    };
    let faces = result(kernel.submit(g, KernelRequest::make_faces(&regions).unwrap()))
        .unwrap()
        .shape;
    let two = result(kernel.submit(
        g,
        KernelRequest::prism(&faces, [0.0; 3], [0.0, 0.0, 2.0]).unwrap(),
    ))
    .unwrap();
    assert_eq!(two.history.result.solids, 2);
    (one, two.shape, faces)
}

fn refusal_of<K: Kernel>(kernel: &K, shape: &ShapeData, faces: &[u32]) -> Error {
    let request = KernelRequest::thick_solid(shape, faces, -2.0, ThickJoin::Arc).unwrap();
    result(kernel.submit(kernel.generation(), request)).unwrap_err()
}

// The fake claims to refuse what the kernel refuses against the shape, "as the kernel
// refuses them": the same error, field for field, for a face the shape hasn't, face 0,
// every face, a shape of two solids, and one of none.
//
// Broke, as break-it found it (fixed since): the fake words each refusal itself ("face 7 doesn't
// exist: the shape has faces 1 to 6" against "faces, face 7, doesn't exist: its shape has faces 1
// to 6"), gives none a suggestion, and names `faces` for a shape of two solids or none, where the
// kernel names `shape`.
#[test]
fn the_fake_refuses_a_thick_solid_as_the_real_kernel_does() {
    let real = silico_core::pool::KernelPool::start_on_demand(
        std::path::Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")),
        1,
    )
    .unwrap();
    let fake = FakeKernel::new(1).unwrap();
    let (real_one, real_two, real_faces) = cubes(&real);
    let (fake_one, fake_two, fake_faces) = cubes(&fake);
    let mut problems = Vec::new();
    for (what, real_shape, fake_shape, faces) in [
        ("face 7", &real_one, &fake_one, vec![7]),
        ("face 0", &real_one, &fake_one, vec![0]),
        ("every face", &real_one, &fake_one, vec![1, 2, 3, 4, 5, 6]),
        ("two solids", &real_two, &fake_two, vec![6]),
        ("no solid", &real_faces, &fake_faces, vec![1]),
    ] {
        let r = refusal_of(&real, real_shape, &faces);
        let f = refusal_of(&fake, fake_shape, &faces);
        let fields = [
            ("code", format!("{:?}", r.code()), format!("{:?}", f.code())),
            (
                "parameter",
                format!("{:?}", r.parameter()),
                format!("{:?}", f.parameter()),
            ),
            (
                "elements",
                format!("{:?}", r.elements()),
                format!("{:?}", f.elements()),
            ),
            ("message", r.message().to_owned(), f.message().to_owned()),
            (
                "suggestion",
                format!("{:?}", r.suggestion()),
                format!("{:?}", f.suggestion()),
            ),
        ];
        for (field, real_says, fake_says) in fields {
            if real_says != fake_says {
                problems.push(Some(format!(
                    "{what}: {field}: the kernel {real_says}, the fake {fake_says}"
                )));
            }
        }
    }
    assert_none(problems);
}

// The real kernel takes the faces as a set (the same bytes either order: thick_solid.rs's
// faces_are_a_set); the fake must too, or a core test on it sees two shapes where the
// kernel has one.
//
// Broke, as break-it found it (fixed since): the fake writes the faces as given ("thick 0 -2 arc
// 5,6" and "... 6,5").
#[test]
fn the_fake_takes_the_faces_as_a_set_as_the_real_kernel_does() {
    let mut real = kernel();
    let c = real
        .make(Primitive::Box {
            dx: 20.0,
            dy: 20.0,
            dz: 20.0,
        })
        .unwrap();
    let real_one = real.thick_solid(&c, &[5, 6], -2.0, ThickJoin::Arc).unwrap();
    let real_other = real.thick_solid(&c, &[6, 5], -2.0, ThickJoin::Arc).unwrap();
    assert_eq!(real_one.shape, real_other.shape, "the real kernel");
    let fake = FakeKernel::new(1).unwrap();
    let g = fake.generation();
    let fc = result(
        fake.submit(
            g,
            KernelRequest::make(Primitive::Box {
                dx: 20.0,
                dy: 20.0,
                dz: 20.0,
            })
            .unwrap(),
        ),
    )
    .unwrap();
    let made = |faces: &[u32]| {
        result(fake.submit(
            g,
            KernelRequest::thick_solid(&fc, faces, -2.0, ThickJoin::Arc).unwrap(),
        ))
        .unwrap()
    };
    let (one, other) = (made(&[5, 6]), made(&[6, 5]));
    assert_eq!(one.history, other.history, "the fake's history");
    assert_eq!(
        FakeKernel::describe(&one.shape),
        FakeKernel::describe(&other.shape),
        "the fake's shapes"
    );
}
