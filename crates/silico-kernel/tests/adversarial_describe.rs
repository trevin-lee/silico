//! break-it: hostile and degenerate shapes for `describe` (docs/design/m4.4-describe.md):
//! mirrored geometry, INTERNAL and EXTERNAL faces, slanted cuts that make ellipses, partial
//! revolves, cones, tori, and boxes at the ends of the length range, random planar solids
//! checked by the divergence theorem, and garbage sent to a worker. Every expected value is
//! a closed form or FreeCAD's (named where it's used).

use super::close;
use super::geometry::{cross, dot, norm, sub};
use super::numbers;
use super::reach::{CONFUSION, ends_off, farther_end_off};

use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};
use std::path::Path;

use close::assert_close;
use numbers::relative_error;
use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::kernel::KernelWorker;
use silico_kernel::test_ops::max_tolerance;
use silico_kernel::{
    Axis, BooleanOp, ChamferSize, Primitive, Profile, Shape, boolean, chamfer, describe_whole,
    extrude, from_brep, from_text_brep, make, revolve, summarize, translate,
};
use silico_protocol::{Blob, Description, EdgeCurve, ShapeData, ShapeSummary, Surface};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/brep")
        .join(name);
    std::fs::read(path).unwrap()
}

fn with_crc(mut body: Vec<u8>) -> Vec<u8> {
    body.extend_from_slice(&crc32fast::hash(&body).to_le_bytes());
    body
}

fn described(shape: &Shape) -> Description {
    let d = describe_whole(shape).unwrap();
    d.validate(1).unwrap();
    d
}

fn assert_point(what: &str, got: [f64; 3], want: [f64; 3], tolerance: f64) {
    let off = (0..3).map(|i| (got[i] - want[i]).abs()).fold(0.0, f64::max);
    assert!(off <= tolerance, "{what}: got {got:?}, want {want:?}");
}

// ---- Mirrored geometry: a plane whose axes are left-handed ----

#[test]
fn a_mirrored_boxs_planes_face_out_of_it() {
    // A 10 × 20 × 30 box mirrored in the plane x = 0 by FreeCAD (`Shape.mirror`, 1.1.3 on
    // OCCT 7.9.3), written as a text B-rep: its planes' axes are left-handed (gp_Ax3
    // indirect: the file's plane 1 has N = −x, X = +z, Y = −y, and N × X = +y), so each
    // plane's normal, Du × Dv, is the opposite of its axis's direction. The box spans
    // x ∈ [−10, 0]; FreeCAD's `Face.normalAt` on its faces gives +x, −x, −y, +y, −z, +z
    // (Face1 at x = 0, Forward, axis −x, normal +x). A point of each face moved 0.01
    // along its normal must be outside the box, and against it inside.
    //
    // Broke before #121's fix: describe takes the plane's axis direction as its normal and reverses
    // it only
    // for a REVERSED face; for a left-handed plane that's the inward normal, so every face
    // of the mirrored box is said to face into it (Face1's normal is −x, not +x).
    let shape = from_text_brep(&fixture("mirrored_box.brep")).unwrap();
    assert!(summarize(&shape).unwrap().valid);
    let d = described(&shape);
    let inside = |p: [f64; 3]| {
        (-10.0..=0.0).contains(&p[0])
            && (0.0..=20.0).contains(&p[1])
            && (0.0..=30.0).contains(&p[2])
    };
    let freecad = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, 1.0],
    ];
    assert_eq!(d.faces.len(), 6);
    for (i, (face, want)) in d.faces.iter().zip(freecad).enumerate() {
        let Surface::Plane { normal, .. } = face.surface else {
            panic!("Face{} isn't a plane", i + 1)
        };
        let at = |t: f64| [0, 1, 2].map(|k| face.centroid[k] + t * normal[k]);
        assert!(
            !inside(at(0.01)) && inside(at(-0.01)),
            "Face{}'s normal {normal:?} faces into the box (FreeCAD's is {want:?})",
            i + 1
        );
        assert_point(&format!("Face{}'s normal", i + 1), normal, want, 1e-12);
    }
}

#[test]
fn a_mirrored_boxs_planes_measure_its_volume_by_the_divergence_theorem() {
    // The same mirrored box: for a solid of flat faces, V = ⅓ Σ A·(n · c) over its faces
    // (n outward, c the centre of area), 6000.
    //
    // Broke before #121's fix: with every normal pointing in, the sum is −6000.
    let shape = from_text_brep(&fixture("mirrored_box.brep")).unwrap();
    let (_, volume, _) = flat_sums(&described(&shape));
    assert_close("⅓ Σ A (n · c)", volume, 6000.0, 1e-9);
}

// ---- Chamfers ----

#[test]
fn every_chamfer_face_of_a_box_faces_out_of_it() {
    // A 10 × 20 × 30 box with each of its twelve edges chamfered 1 mm in turn: the chamfer
    // face bisects the two faces it joins, so its outward normal is the sum of their
    // outward normals over √2, pointing away from the box's middle (5, 10, 15); and the
    // solid's flat faces satisfy Σ A·n = 0. FreeCAD 1.1.3 agrees: on a 1 × 1 × 10.15 box
    // with Edge3 chamfered 0.05, the chamfer face (Face3, Forward) has `normalAt`
    // (−0.7071, 0.7071, 0), out of the box, while its plane's axis is (0.7071, −0.7071, 0)
    // (left-handed: `Surface.normal`, Du × Dv, is the opposite).
    //
    // Broke before #121's fix: OCCT's chamfer (ChFiKPart) makes the chamfer face's plane
    // left-handed, and
    // describe takes the plane's axis for its normal: a chamfer face is said to face into
    // the solid, on a solid Silico's own Chamfer builds.
    let shape = make(&Primitive::Box {
        dx: 10.0,
        dy: 20.0,
        dz: 30.0,
    })
    .unwrap();
    let middle = [5.0, 10.0, 15.0];
    let mut wrong = Vec::new();
    for edge in 1..=12 {
        let built = chamfer(&shape, &[edge], ChamferSize::Equal { distance: 1.0 }, false).unwrap();
        let d = described(&built.shape);
        let slanted: Vec<_> = d
            .faces
            .iter()
            .filter(|f| matches!(f.surface, Surface::Plane { normal, .. } if normal.iter().filter(|c| c.abs() > 0.5).count() != 1))
            .collect();
        assert_eq!(slanted.len(), 1, "Edge{edge}: {:?}", d.faces);
        let Surface::Plane { normal, .. } = slanted[0].surface else {
            unreachable!()
        };
        let away = [0, 1, 2].map(|k| slanted[0].centroid[k] - middle[k]);
        let (closure, volume, _) = flat_sums(&d);
        if dot(normal, away) <= 0.0 || closure > 1e-9 {
            wrong.push(format!(
                "Edge{edge}: normal {normal:?} at {:?}, Σ A·n {closure:e}, ⅓ Σ A (n · c) {volume}",
                slanted[0].centroid
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "chamfer faces facing in:\n{}",
        wrong.join("\n")
    );
}

// ---- INTERNAL and EXTERNAL faces ----

#[test]
fn a_box_with_an_internal_or_external_face_is_described_every_edge_with_its_ends() {
    // A 10 × 20 × 30 box whose face at x = 0 is INTERNAL, or EXTERNAL, in its shell
    // (tests/fixtures/brep/README.md). Silico reads, measures, and meshes it; FreeCAD lists
    // each of its edges' two vertices (`Edge.Vertexes`). Each of its twelve edges is a
    // line between two of its corners, as long as the distance between them.
    //
    // Broke before #121's fix: TopExp::MapShapes keeps each edge as first met, so the four edges of
    // the
    // INTERNAL (or EXTERNAL) Face1 are kept INTERNAL (EXTERNAL), and TopExp::Vertices with
    // the orientation taken gives neither of their vertices (an INTERNAL vertex is neither
    // FORWARD nor REVERSED): describe throws "an edge without both its vertices" and the
    // whole shape is refused, as a kernel failure that names no edge.
    for name in ["box_internal_face1.bin", "box_external_face1.bin"] {
        let shape = from_brep(&with_crc(fixture(name))).unwrap();
        let d = describe_whole(&shape)
            .unwrap_or_else(|e| panic!("{name}: refused: {e} ({:?})", e.kind()));
        d.validate(1).unwrap();
        assert_eq!(d.edges.len(), 12, "{name}");
        for (i, e) in d.edges.iter().enumerate() {
            let span = norm([0, 1, 2].map(|k| e.end[k] - e.start[k]));
            assert_close(&format!("{name}: Edge{}", i + 1), e.length, span, 1e-12);
        }
    }
}

// ---- Ellipses, arcs, and their measures ----

/// A slab above the plane through (0, 0, 10) that rises `degrees` along +x: a 40 × 40
/// rectangle on it, extruded 30 along its upward normal.
fn slab(degrees: f64) -> Shape {
    let t = libm::tan(degrees.to_radians());
    let at = |x: f64, y: f64| [x, y, 10.0 + x * t];
    let profile = Profile {
        points: vec![
            at(-20.0, -20.0),
            at(20.0, -20.0),
            at(20.0, 20.0),
            at(-20.0, 20.0),
        ],
    };
    extrude(&profile, 30.0, None).unwrap().shape
}

/// An ellipse's perimeter, by the trapezoid rule over its whole period (exponentially
/// convergent for a smooth periodic integrand), independent of OCCT.
fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    let n = 4096;
    let h = 2.0 * PI / n as f64;
    (0..n)
        .map(|i| {
            let t = i as f64 * h;
            let (s, c) = (libm::sin(t), libm::cos(t));
            libm::sqrt(a * a * s * s + b * b * c * c)
        })
        .sum::<f64>()
        * h
}

#[test]
fn a_cylinder_cut_on_a_slant_has_an_ellipse_of_its_measures_and_a_top_facing_up_the_slant() {
    // A cylinder r 5, h 20, less everything above the plane z = 10 + x · tan 30°: its rim
    // there is an ellipse of semi-axes 5 / cos 30° and 5, perimeter by the trapezoid rule;
    // its top, that ellipse's inside, of area π · a · b, its centre of area (0, 0, 10), its
    // outward normal (−sin 30°, 0, cos 30°).
    let cylinder = make(&Primitive::Cylinder {
        radius: 5.0,
        height: 20.0,
    })
    .unwrap();
    let cut = boolean(BooleanOp::Cut, &cylinder, &slab(30.0))
        .unwrap()
        .shape;
    let d = described(&cut);
    let theta = 30f64.to_radians();
    let (a, b) = (5.0 / libm::cos(theta), 5.0);
    let ellipses: Vec<_> = d
        .edges
        .iter()
        .filter(|e| matches!(e.curve, EdgeCurve::Ellipse { .. }))
        .collect();
    assert_eq!(ellipses.len(), 1, "{:?}", d.edges);
    let EdgeCurve::Ellipse {
        axis,
        major_radius,
        minor_radius,
    } = &ellipses[0].curve
    else {
        unreachable!()
    };
    assert_close("the major radius", *major_radius, a, 1e-12);
    assert_close("the minor radius", *minor_radius, b, 1e-12);
    assert_point("the ellipse's centre", axis.origin, [0.0, 0.0, 10.0], 1e-9);
    assert_close(
        "the ellipse's perimeter",
        ellipses[0].length,
        ellipse_perimeter(a, b),
        1e-9,
    );
    let top = d
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface::Plane { normal, .. } if normal[0] != 0.0))
        .unwrap();
    let Surface::Plane { normal, .. } = top.surface else {
        unreachable!()
    };
    assert_point(
        "the top's normal",
        normal,
        [-libm::sin(theta), 0.0, libm::cos(theta)],
        1e-12,
    );
    assert_close("the top's area", top.area, PI * a * b, 1e-9);
    assert_point("the top's centre", top.centroid, [0.0, 0.0, 10.0], 1e-9);
}

#[test]
fn a_turned_rectangles_arcs_measure_their_turn_and_its_flat_faces_face_out() {
    // The rectangle x ∈ [2, 5], z ∈ [0, 3] in the XZ plane turned about the z axis by 90°,
    // 180°, and 360°. Its arcs, of radius 2 and 5, are each r · angle long; for a part
    // turn, each arc's middle is halfway round, at angle/2 from +x. Its flat faces: the
    // bottom (z = 0) faces −z, the top (z = 3) +z, as the solid lies in z ∈ [0, 3]; for a
    // part turn, its end at the start faces −y, and at 90° the other end faces −x
    // (FreeCAD 1.1.3's `Face.normalAt` on `Face.revolve` of the same face: Face1 −z,
    // Face3 +z, Face5 −y, Face6 −x). Volume by Pappus: area 9 times the centroid's path,
    // 3.5 · angle.
    //
    // Broke before #121's fix: OCCT's revolve (BRepSweep_Rotation) gives the bottom a plane whose
    // axes are
    // left-handed: its axis is +z, its normal (Du × Dv) −z, and the face is FORWARD.
    // describe takes the axis for the normal, so the bottom is said to face +z, into the
    // solid (FreeCAD's Face1 normalAt is −z), on a solid Silico's own Revolve builds.
    let profile = Profile {
        points: vec![
            [2.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [5.0, 0.0, 3.0],
            [2.0, 0.0, 3.0],
        ],
    };
    let axis = Axis {
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
    };
    for degrees in [90.0, 180.0, 360.0] {
        let angle = f64::to_radians(degrees);
        let built = revolve(&profile, &axis, degrees).unwrap();
        let d = described(&built.shape);
        assert_close(
            &format!("{degrees}°: the volume"),
            summarize(&built.shape).unwrap().volume,
            9.0 * 3.5 * angle,
            1e-9,
        );
        let mut arcs = 0;
        for e in &d.edges {
            if let EdgeCurve::Circle { axis, radius } = &e.curve {
                arcs += 1;
                assert!(*radius == 2.0 || *radius == 5.0, "{radius}");
                assert_close(
                    &format!("{degrees}°: an arc's length"),
                    e.length,
                    radius * angle,
                    1e-12,
                );
                assert_eq!(axis.direction[2].abs(), 1.0);
                if degrees < 360.0 {
                    let half = angle / 2.0;
                    assert_point(
                        &format!("{degrees}°: an arc's middle"),
                        [e.middle[0], e.middle[1].abs(), 0.0],
                        [radius * libm::cos(half), radius * libm::sin(half), 0.0],
                        1e-9,
                    );
                }
            }
        }
        // Four: the top's and the bottom's, at radius 2 and 5 (for a whole turn, the tube's
        // annular top and bottom are each bounded by two whole circles).
        assert_eq!(arcs, 4, "{degrees}°");
        for (i, f) in d.faces.iter().enumerate() {
            let Surface::Plane { normal, .. } = f.surface else {
                continue;
            };
            let c = f.centroid;
            let want = if c[2] == 0.0 {
                [0.0, 0.0, -1.0]
            } else if c[2] == 3.0 {
                [0.0, 0.0, 1.0]
            } else if c[1].abs() < 1e-12 && c[0] > 0.0 {
                [0.0, -1.0, 0.0]
            } else if c[0].abs() < 1e-12 {
                [-1.0, 0.0, 0.0]
            } else {
                // 180°: the far end, at y = 0 on the −x side, faces −y too.
                [0.0, -1.0, 0.0]
            };
            assert_point(
                &format!("{degrees}°: Face{}'s normal (centre {c:?})", i + 1),
                normal,
                want,
                1e-12,
            );
        }
    }
}

#[test]
fn a_cut_that_leaves_an_internal_edge_is_described_with_that_edge_and_its_ends() {
    // A triangular prism (the triangle of radius 1 about (5, 0, 0) on the plane of normal
    // (sin 2.1511 · cos π, sin 2.1511 · sin π, cos 2.1511), as `polygon` lays it out, 0.5
    // along that normal) less a 10 mm cube from (5, 0, 0): the cube's edge x = 5, z = 0
    // lies in the prism's bottom face, so OCCT's cut leaves it there as an INTERNAL edge.
    // FreeCAD 1.1.3 makes the same: a valid compound of 5 faces, 11 edges, 8 vertices,
    // volume 0.6495, its Edge11 INTERNAL, from (5, 0, 0) to (5, 0.5, 0), 0.5 long, both
    // its vertices listed. Silico's boolean accepts it as valid.
    //
    // Broke before #121's fix: describe refuses the whole solid, "Standard_Failure: an edge without
    // both its
    // vertices" (TopExp::Vertices with the orientation taken gives an INTERNAL edge no
    // FORWARD or REVERSED vertex), naming no edge: the result of two of Silico's own
    // operations can't be listed.
    let n = direction(2.1511169518519266, PI);
    let prism = extrude(&polygon([5.0, 0.0, 0.0], n, 1.0, 3, 0.0), 0.5, None)
        .unwrap()
        .shape;
    let cube = translate(
        &make(&Primitive::Box {
            dx: 10.0,
            dy: 10.0,
            dz: 10.0,
        })
        .unwrap(),
        [5.0, 0.0, 0.0],
    )
    .unwrap()
    .shape;
    let cut = boolean(BooleanOp::Cut, &prism, &cube).unwrap().shape;
    let summary = summarize(&cut).unwrap();
    assert!(summary.valid);
    assert_close("the volume", summary.volume, 0.649519052838329, 1e-9);
    let d = describe_whole(&cut).unwrap_or_else(|e| panic!("refused: {e} ({:?})", e.kind()));
    d.validate(1).unwrap();
    assert_eq!((d.faces.len(), d.edges.len(), d.vertices.len()), (5, 11, 8));
    let internal: Vec<_> = d
        .edges
        .iter()
        .filter(|e| (e.length - 0.5).abs() < 1e-9 && e.start[0] == 5.0 && e.end[0] == 5.0)
        .collect();
    assert_eq!(internal.len(), 1, "{:?}", d.edges);
}

// ---- Cones and tori at their limits ----

#[test]
fn a_cone_from_a_point_has_its_apex_at_its_base() {
    // r 0 to 4, h 6: its apex at the origin, its half-angle atan(4/6); its radius
    // at its axis's origin at least 0, and origin − direction · radius / tan(half-angle)
    // the apex; its side's area π · 4 · √(4² + 6²).
    let d = described(
        &make(&Primitive::Cone {
            radius1: 0.0,
            radius2: 4.0,
            height: 6.0,
        })
        .unwrap(),
    );
    let side = d
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface::Cone { .. }))
        .unwrap();
    let Surface::Cone {
        axis,
        radius,
        half_angle,
    } = &side.surface
    else {
        unreachable!()
    };
    // +0.5880026035475675, widening up its axis, as FreeCAD 1.1.3's Part::Cone gives it.
    assert_close("the half-angle", *half_angle, libm::atan(4.0 / 6.0), 1e-12);
    let apex =
        [0, 1, 2].map(|k| axis.origin[k] - axis.direction[k] * radius / libm::tan(*half_angle));
    assert_point("the apex", apex, [0.0; 3], 1e-9);
    assert_close(
        "the side's area",
        side.area,
        PI * 4.0 * libm::sqrt(52.0),
        1e-12,
    );
    let apexes: Vec<_> = d
        .edges
        .iter()
        .filter(|e| e.curve == EdgeCurve::Degenerated)
        .collect();
    assert_eq!(apexes.len(), 1);
    assert_point("the degenerated edge", apexes[0].start, [0.0; 3], 1e-12);
}

#[test]
fn a_cone_whose_radii_differ_by_the_least_still_has_a_finite_apex_or_is_refused() {
    // r 4 to 4 − 2e-7 over 6: a half-angle of about 3.3e-8, its apex 1.2e8 away. Either
    // OCCT makes it and every value is finite and checked, its side's area
    // π (r1 + r2) √((r1 − r2)² + h²), or it's refused with a reason.
    let (r1, r2, h) = (4.0, 4.0 - 2e-7, 6.0);
    let Ok(shape) = make(&Primitive::Cone {
        radius1: r1,
        radius2: r2,
        height: h,
    }) else {
        return;
    };
    let d = described(&shape);
    let side = d
        .faces
        .iter()
        .find(|f| !matches!(f.surface, Surface::Plane { .. }))
        .unwrap();
    let want = PI * (r1 + r2) * libm::sqrt((r1 - r2) * (r1 - r2) + h * h);
    assert_close("the side's area", side.area, want, 1e-9);
    if let Surface::Cone {
        radius, half_angle, ..
    } = side.surface
    {
        assert!((radius / libm::tan(half_angle)).is_finite());
    }
}

#[test]
fn a_cone_of_equal_radii_is_a_cylinder_or_is_refused() {
    // r 4 to 4: no apex at all. If OCCT makes it, its side isn't a cone of half-angle 0
    // (whose apex would be infinitely far): it's a cylinder of radius 4, area 2π · 4 · 6.
    let Ok(shape) = make(&Primitive::Cone {
        radius1: 4.0,
        radius2: 4.0,
        height: 6.0,
    }) else {
        return;
    };
    let d = described(&shape);
    for f in &d.faces {
        if let Surface::Cone { half_angle, .. } = f.surface {
            assert!(half_angle != 0.0, "a cone of half-angle 0: {f:?}");
        }
    }
    let side = d
        .faces
        .iter()
        .find(|f| !matches!(f.surface, Surface::Plane { .. }))
        .unwrap();
    assert_close("the side's area", side.area, 48.0 * PI, 1e-9);
}

#[test]
fn a_horn_torus_and_one_just_past_it_have_their_radii_and_area() {
    // R = r = 2 (the tube touches the axis), and r = 2 + 5e-8, which the primitive's check
    // allows (within the length tolerance): radii as given, area 4π²Rr, every value
    // checked.
    for minor in [2.0, 2.0 + 5e-8] {
        let Ok(shape) = make(&Primitive::Torus {
            major_radius: 2.0,
            minor_radius: minor,
        }) else {
            continue;
        };
        let d = described(&shape);
        assert_eq!(d.faces.len(), 1);
        // OCCT makes a horn torus's face a surface of revolution, not a torus, when it's
        // revolved as Silico and FreeCAD 1.1.3's Part::Torus feature build it: describe says
        // what OCCT made. (`Part.makeTorus(2, 2)`, through BRepPrimAPI_MakeTorus, instead
        // gives a toroid.)
        match d.faces[0].surface {
            Surface::Torus {
                major_radius,
                minor_radius,
                ..
            } => assert_eq!((major_radius, minor_radius), (2.0, minor)),
            Surface::Revolution => {}
            ref other => panic!("{other:?}"),
        }
        assert_close(
            "the area",
            d.faces[0].area,
            4.0 * PI * PI * 2.0 * minor,
            1e-9,
        );
    }
}

// ---- The ends of the length range ----

#[test]
fn boxes_and_cylinders_at_the_ends_of_the_length_range_measure_exactly() {
    // The smallest and largest lengths a primitive takes (just above 1e-7, and 1e6): a
    // box's areas and lengths, and a cylinder's rim, 2πr, to the relative precision.
    for s in [1.0000001e-7, 1e6 / 3.0] {
        let d = described(
            &make(&Primitive::Box {
                dx: s,
                dy: 2.0 * s,
                dz: 3.0 * s,
            })
            .unwrap(),
        );
        let mut areas: Vec<f64> = d.faces.iter().map(|f| f.area).collect();
        areas.sort_by(f64::total_cmp);
        for (got, want) in areas.iter().zip([2.0, 2.0, 3.0, 3.0, 6.0, 6.0]) {
            assert_close(&format!("{s}: an area"), *got, want * s * s, 1e-9);
        }
        for e in &d.edges {
            let span = norm([0, 1, 2].map(|k| e.end[k] - e.start[k]));
            assert_close(&format!("{s}: an edge"), e.length, span, 1e-9);
        }
        let d = described(
            &make(&Primitive::Cylinder {
                radius: s,
                height: s,
            })
            .unwrap(),
        );
        for e in &d.edges {
            if let EdgeCurve::Circle { radius, .. } = e.curve {
                assert_close(&format!("{s}: a rim"), e.length, 2.0 * PI * radius, 1e-9);
                // A whole circle's middle is opposite its start, 2r away.
                assert_close(
                    &format!("{s}: a rim's middle"),
                    norm([0, 1, 2].map(|k| e.middle[k] - e.start[k])),
                    2.0 * radius,
                    1e-9,
                );
            }
        }
    }
}

// ---- Garbage to a worker ----

#[test]
fn a_worker_asked_to_describe_garbage_says_so_and_goes_on() {
    // Bytes that aren't a B-rep, none at all, and a B-rep cut short: each a structured
    // refusal, and the worker then describes a box as it should.
    let mut worker = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let good = worker
        .make(Primitive::Box {
            dx: 1.0,
            dy: 2.0,
            dz: 3.0,
        })
        .unwrap();
    let mut cut_short = good.brep().as_bytes().to_vec();
    cut_short.truncate(cut_short.len() / 2);
    for (what, bytes) in [
        ("garbage", b"not a brep at all".to_vec()),
        ("nothing", Vec::new()),
        ("cut short", cut_short.clone()),
        (
            "cut short, its checksum fixed",
            with_crc(cut_short[..cut_short.len() - 4].to_vec()),
        ),
    ] {
        let err = worker
            .describe(&ShapeData::unchecked(Blob::inline(bytes)))
            .unwrap_err();
        assert!(
            matches!(
                err.code(),
                ErrorCode::InvalidInput | ErrorCode::KernelFailed
            ),
            "{what}: {err} ({:?})",
            err.code()
        );
        let d = worker.describe(&good).unwrap();
        assert_eq!((d.faces.len(), d.edges.len(), d.vertices.len()), (6, 12, 8));
    }
}

#[test]
fn a_worker_claiming_endless_elements_is_refused_at_its_first_batch_against_the_summary() {
    // A test worker answering every batch with as many sound faces as it asks for (1,000)
    // and a total of u32::MAX: unchecked, `KernelWorker::describe` would ask 4,294,968
    // batches of faces. Checked against the box's summary (6 faces, by hand), the first
    // batch is the worker's fault: a summary and one batch asked, no more.
    use silico_core::kernel::KernelRequest;
    use silico_protocol::{DebugOp, Misbehavior};
    let mut worker =
        KernelWorker::start_worker(Path::new(env!("CARGO_BIN_EXE_silico-kernel-test-worker")))
            .unwrap();
    worker
        .run(KernelRequest::debug(DebugOp::Misbehave(
            Misbehavior::EndlessDescription,
        )))
        .unwrap();
    let block = worker
        .make(Primitive::Box {
            dx: 1.0,
            dy: 2.0,
            dz: 3.0,
        })
        .unwrap();
    let sent = worker.requests_sent();
    let err = worker.describe(&block).unwrap_err();
    assert_eq!(err.code(), ErrorCode::ProtocolError, "{err}");
    assert_eq!(
        err.cause(),
        Some("it says the shape has 4294967295 faces, and its summary counts 6")
    );
    assert_eq!(worker.requests_sent(), sent + 2);
    // A test worker told nothing describes as a worker does: the box whole, 6, 12, and 8.
    let mut plain =
        KernelWorker::start_worker(Path::new(env!("CARGO_BIN_EXE_silico-kernel-test-worker")))
            .unwrap();
    let block = plain
        .make(Primitive::Box {
            dx: 1.0,
            dy: 2.0,
            dz: 3.0,
        })
        .unwrap();
    let d = plain.describe(&block).unwrap();
    assert_eq!((d.faces.len(), d.edges.len(), d.vertices.len()), (6, 12, 8));
}

// ---- Random flat solids: the divergence theorem ----

/// For a solid of flat faces: Σ A·n over its faces (0 for a closed solid), as its length
/// relative to the total area, and ⅓ Σ A·(n · c), its volume.
fn flat_sums(d: &Description) -> (f64, f64, f64) {
    let (mut sum, mut total, mut volume, mut scale) = ([0.0; 3], 0.0, 0.0, 0.0);
    for f in &d.faces {
        let Surface::Plane { normal, .. } = f.surface else {
            panic!("a face that isn't flat: {f:?}")
        };
        for k in 0..3 {
            sum[k] += f.area * normal[k];
        }
        total += f.area;
        volume += f.area * dot(normal, f.centroid) / 3.0;
        scale += f.area * dot(normal, f.centroid).abs() / 3.0;
    }
    (norm(sum) / total, volume, scale)
}

/// A unit vector from two angles.
pub fn direction(polar: f64, azimuth: f64) -> [f64; 3] {
    let (sp, cp) = (libm::sin(polar), libm::cos(polar));
    [sp * libm::cos(azimuth), sp * libm::sin(azimuth), cp]
}

/// A convex polygon of `n` corners on a circle of radius `r` about `origin`, in the plane
/// of normal `n̂`, counterclockwise seen from its tip.
pub fn polygon(origin: [f64; 3], normal: [f64; 3], r: f64, corners: usize, turn: f64) -> Profile {
    let helper = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = cross(normal, helper);
    let u = u.map(|x| x / norm(u));
    let v = cross(normal, u);
    let points = (0..corners)
        .map(|i| {
            let a = turn + 2.0 * PI * i as f64 / corners as f64;
            let (c, s) = (r * libm::cos(a), r * libm::sin(a));
            [0, 1, 2].map(|k| origin[k] + c * u[k] + s * v[k])
        })
        .collect();
    Profile { points }
}

#[derive(Debug, Clone)]
enum Part {
    Box([f64; 3], [f64; 3]),
    Prism {
        origin: [f64; 3],
        normal: (f64, f64),
        radius: f64,
        corners: usize,
        turn: f64,
        length: f64,
        lean: Option<(f64, f64)>,
    },
    /// A box at a corner, its edges `edges` chamfered by `fraction` of its least side.
    Chamfered([f64; 3], [f64; 3], Vec<u32>, f64),
}

fn part() -> impl Strategy<Value = Part> {
    let coordinate = prop_oneof![Just(0.0), Just(5.0), -10.0..10.0f64];
    let size = prop_oneof![Just(10.0), Just(1e-3), 0.5..15.0f64];
    let angle = prop_oneof![Just(0.0), Just(FRAC_PI_2), Just(PI), 0.0..PI];
    prop_oneof![
        (
            [coordinate.clone(), coordinate.clone(), coordinate.clone()],
            [size.clone(), size.clone(), size]
        )
            .prop_map(|(at, size)| Part::Box(at, size)),
        (
            [coordinate.clone(), coordinate.clone(), coordinate],
            (angle.clone(), angle.clone()),
            1.0..8.0f64,
            3usize..9,
            0.0..1.0f64,
            0.5..12.0f64,
            proptest::option::of((0.0..0.45f64, angle)),
        )
            .prop_map(|(origin, normal, radius, corners, turn, length, lean)| {
                Part::Prism {
                    origin,
                    normal,
                    radius,
                    corners,
                    turn,
                    length,
                    lean,
                }
            }),
        (
            [-5.0..5.0f64, -5.0..5.0f64, -5.0..5.0f64],
            [1.0..12.0f64, 1.0..12.0f64, 1.0..12.0f64],
            proptest::collection::btree_set(1u32..=12, 1..4),
            0.05..0.45f64,
        )
            .prop_map(|(at, size, edges, fraction)| Part::Chamfered(
                at,
                size,
                edges.into_iter().collect(),
                fraction
            )),
    ]
}

fn build(part: &Part) -> Option<Shape> {
    match *part {
        Part::Box(at, [dx, dy, dz]) => {
            let b = make(&Primitive::Box { dx, dy, dz }).ok()?;
            Some(translate(&b, at).ok()?.shape)
        }
        Part::Chamfered(at, [dx, dy, dz], ref edges, fraction) => {
            let b = make(&Primitive::Box { dx, dy, dz }).ok()?;
            let distance = fraction * dx.min(dy).min(dz);
            let c = chamfer(&b, edges, ChamferSize::Equal { distance }, false).ok()?;
            Some(translate(&c.shape, at).ok()?.shape)
        }
        Part::Prism {
            origin,
            normal,
            radius,
            corners,
            turn,
            length,
            lean,
        } => {
            let n = direction(normal.0, normal.1);
            let profile = polygon(origin, n, radius, corners, turn);
            // A lean off the normal, by a polar angle under 0.45 rad about it.
            let direction = lean.map(|(tilt, about)| {
                let helper = if n[0].abs() < 0.9 {
                    [1.0, 0.0, 0.0]
                } else {
                    [0.0, 1.0, 0.0]
                };
                let u = cross(n, helper);
                let u = u.map(|x| x / norm(u));
                let v = cross(n, u);
                let (s, c) = (libm::sin(tilt), libm::cos(tilt));
                let (sa, ca) = (libm::sin(about), libm::cos(about));
                [0, 1, 2].map(|k| c * n[k] + s * (ca * u[k] + sa * v[k]))
            });
            Some(extrude(&profile, length, direction).ok()?.shape)
        }
    }
}

/// The furthest an edge's end may be from its corner in a random boolean, whatever the
/// corner's tolerance, so that a tolerance gone wild excuses nothing. A corner takes in
/// another across a plate 0.001 thick, the thinnest these solids come, so the furthest of
/// [`open_cornered`]'s is 1.0e-3; and where a side crosses the plate at a slant φ the two are
/// 0.001 / sin φ apart, up to this at 5.7°: past it in about one random round in ten thousand,
/// by a simulation of the corners alone.
const FARTHEST_END: f64 = 1e-2;

/// A flat solid whose every measure held.
struct Flat {
    summary: ShapeSummary,
    description: Description,
    /// How far its edges' ends are off their corners, added up: nothing, or what a boolean's
    /// reach left.
    open: f64,
}

/// The property, for `a` alone or one boolean of `a` and `b`, or nothing for one that isn't
/// built, isn't valid, or holds nothing: every face is flat, so Σ A·n = 0 and ⅓ Σ A·(n · c)
/// is the volume OCCT measures (a normal facing in breaks both); and every edge is straight,
/// as long as its corners are apart, its middle halfway between them.
///
/// OCCT's booleans, run with FreeCAD's fuzzy value, can end an edge off its corner, by up to
/// the corner's tolerance, as FreeCAD 1.1.3's do ([`open_cornered`]). Then each end is held
/// to that tolerance and to [`FARTHEST_END`] (to √2 of them, the most [`farther_end_off`]
/// overstates it by), and Σ A·n to what the open corners can put the faces' areas off: an end
/// `g` off its corner leaves the boundary of each of the edge's two faces open by `g`, and its
/// area off by at most `g · D`, for a solid `D` across ([`super::reach`]).
fn flat_solid_is_closed(
    a: &Part,
    b: &Part,
    op: Option<BooleanOp>,
) -> Result<Option<Flat>, TestCaseError> {
    let Some(sa) = build(a) else { return Ok(None) };
    let shape = match op {
        None => sa,
        Some(op) => {
            let Some(sb) = build(b) else { return Ok(None) };
            match boolean(op, &sa, &sb) {
                Ok(built) => built.shape,
                Err(_) => return Ok(None),
            }
        }
    };
    let summary = summarize(&shape).unwrap();
    if !summary.valid || summary.volume <= 1e-9 {
        return Ok(None);
    }
    let d = describe_whole(&shape).unwrap();
    prop_assert_eq!(
        &describe_whole(&shape).unwrap(),
        &d,
        "describe twice, differently"
    );
    let tolerance = max_tolerance(&shape).unwrap();
    let mut open = 0.0;
    for (i, e) in d.edges.iter().enumerate() {
        prop_assert!(e.curve.is_straight(), "Edge{} isn't straight: {e:?}", i + 1);
        let (span, end) = (norm(sub(e.end, e.start)), farther_end_off(e));
        if relative_error(e.length, span) < 1e-9 && end <= 1e-9 * (1.0 + span) {
            continue;
        }
        prop_assert!(
            op.is_some() && end <= SQRT_2 * tolerance.min(FARTHEST_END),
            "Edge{}, an end {end:e} off its corner, the solid's tolerance {tolerance:e}: {e:?}",
            i + 1
        );
        open += ends_off(e);
    }
    let [low, high] = summary.bounds.unwrap();
    let corners = 2.0 * open * norm(sub(high, low));
    // A face thinner than its open corner is wide can measure below nothing, by no more than
    // the open corners cost it, and the core refuses its solid's description, as designed
    // (docs/design/m4.4-describe.md); nothing else of the description is wrong.
    let mut mended = d.clone();
    for f in &mut mended.faces {
        if f.area < 0.0 && f.area >= -corners {
            f.area = 0.0;
        }
    }
    prop_assert_eq!(mended.validate(1), Ok(()));
    let (closure, volume, scale) = flat_sums(&d);
    let allowed = 1e-8 + corners / summary.area;
    prop_assert!(
        closure < allowed,
        "Σ A·n is {closure:e} of the area, {allowed:e} allowed: {d:?}"
    );
    // To 1e-8 of the terms' size (⅓ Σ A |n · c|), not of the volume: a sliver far from
    // the origin is a difference of terms each ~1e9 times it (#121's review: 0.001 ×
    // 0.5 × 0.001 at (5, −8, 5), 5.157e-9, off by 3.4e-16). And OCCT sums its faces about a
    // point p inside the solid, not the origin, which is ⅓ p · Σ A·n apart: nothing where
    // the solid is closed.
    let farthest = norm([0, 1, 2].map(|k| low[k].abs().max(high[k].abs())));
    prop_assert!(
        (volume - summary.volume).abs() <= 1e-8 * scale + farthest * closure * summary.area / 3.0,
        "⅓ Σ A (n · c) = {volume}, volume {}, terms {scale}",
        summary.volume
    );
    Ok(Some(Flat {
        summary,
        description: d,
        open,
    }))
}

#[test]
fn every_flat_solid_is_closed_and_measures_its_volume_by_its_faces() {
    // Boxes, chamfered boxes, and prisms of convex polygons on any plane, straight or
    // leaning, alone or cut, fused, or in common.
    //
    // BROKE, two ways, both mended since: a chamfer face's plane is left-handed, and
    // describe said it faces in (minimized: every_chamfer_face_of_a_box_faces_out_of_it; a
    // box less a 1 × 1 × 10.15 box with Edge3 chamfered 0.05 gave Σ A·n of 2.4e-3 of the
    // area); and some cuts leave an INTERNAL edge where one solid's edge lies in the other's
    // face, and describe refused the solid, "an edge without both its vertices"
    // (a_cut_that_leaves_an_internal_edge_is_described_with_that_edge_and_its_ends).
    let (held, open) = (Cell::new(0), Cell::new(0));
    let config = ProptestConfig {
        cases: 1000,
        failure_persistence: None,
        // Fixed, so a red run is red every time (as adversarial_fillet's).
        rng_seed: proptest::test_runner::RngSeed::Fixed(0xde5c_01be),
        ..ProptestConfig::default()
    };
    proptest!(config, |(
        a in part(),
        b in part(),
        op in prop_oneof![
            Just(None),
            Just(Some(BooleanOp::Cut)),
            Just(Some(BooleanOp::Fuse)),
            Just(Some(BooleanOp::Common)),
        ],
    )| {
        if let Some(flat) = flat_solid_is_closed(&a, &b, op)? {
            held.set(held.get() + 1);
            open.set(open.get() + u32::from(flat.open > 0.0));
        }
    });
    // One solid in about 5,000 has an open corner (24 of some 123,000, over 150 random seeds),
    // so more than 5 of a round's is one seed in tens of millions; and the property held 793
    // or more of each round's 1,000 cases, the rest not built or empty.
    assert!(open.get() <= 5, "{} solids with an open corner", open.get());
    assert!(held.get() >= 700, "only {} solids held", held.get());
}

/// A cut that leaves a corner open, `a` less `b`, and their fuse and common.
struct OpenCornered {
    /// The seed that first met it.
    seed: u64,
    a: Part,
    b: Part,
    /// The cut's volume by hand: `a` clipped by `b`'s planes.
    cut_by_hand: f64,
    /// FreeCAD 1.1.3's `-1.0` cut, fuse, and common of the same B-reps: each one's volume, its
    /// area, and how many faces, edges, and vertices it has.
    freecads: [(f64, f64, [u32; 3]); 3],
}

/// The cuts the random solids turned up (#557), shrunk: OCCT's doing under FreeCAD's fuzzy
/// value, and so FreeCAD's too, whose cut of each has the same edges off the same corners.
/// Where two sides cross at a small angle, or a side's a hair from a corner, one corner takes
/// in what comes near it (booleans.md, "Corners left open"). With no fuzzy value FreeCAD's
/// cut of each is right, but for 15674171670305310883's, whose chamfered box brings a
/// tolerance of 1e-4 with it.
fn open_cornered() -> [OpenCornered; 21] {
    let prism = |origin, normal, radius, corners, turn, length, lean| Part::Prism {
        origin,
        normal,
        radius,
        corners,
        turn,
        length,
        lean,
    };
    let chamfered = |at, size, edge, fraction| Part::Chamfered(at, size, vec![edge], fraction);
    [
        OpenCornered {
            seed: 15180062001437937686,
            a: prism(
                [0.0, 0.0, 1.0150873316666198],
                (PI, 0.0),
                6.9364254413558095,
                4,
                0.7107686206962165,
                1.8930255115485377,
                Some((1.078848257727882e-5, 0.0)),
            ),
            b: prism(
                [0.0, 5.0, 0.0],
                (0.0, 0.0),
                6.019056161867015,
                3,
                0.5125224378447487,
                0.5,
                None,
            ),
            cut_by_hand: 170.754163095,
            freecads: [
                (170.75415393997588, 314.8672417575051, [10, 24, 16]),
                (194.28560371844722, 319.68745072375464, [11, 27, 18]),
                (11.407898279337363, 56.81150109619709, [6, 12, 8]),
            ],
        },
        OpenCornered {
            seed: 6950285038709026906,
            a: prism(
                [0.0, 0.0, 0.0],
                (0.0, 0.0),
                1.0,
                6,
                0.05102485069846672,
                0.5,
                Some((0.08676015366886049, 2.78463895663187)),
            ),
            b: Part::Box(
                [-5.705508411844565, 0.0, 0.0],
                [12.025963538116924, 10.0, 0.001],
            ),
            cut_by_hand: 1.29773913824,
            freecads: [
                (1.2977393769722312, 8.200409564860992, [10, 24, 16]),
                (1.4179997126910628, 246.16244044532638, [16, 41, 27]),
                (0.0012989680751727423, 2.602678598446136, [7, 15, 10]),
            ],
        },
        OpenCornered {
            seed: 2809933156685940365,
            a: Part::Box([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
            b: prism(
                [0.0, -1.4433099880243982, 0.0],
                (0.0, 0.0),
                1.5337716479399381,
                4,
                0.24924896789104758,
                6.442288644375368,
                Some((0.028206222910503075, 0.0)),
            ),
            cut_by_hand: 1000.0,
            freecads: [
                (1000.0, 599.9999999999999, [6, 13, 9]),
                (1030.3103942961045, 665.316318852245, [12, 26, 17]),
                (0.0, 0.0, [0, 0, 0]),
            ],
        },
        OpenCornered {
            seed: 7188355497554035100,
            a: prism(
                [0.0, 0.0, 0.0],
                (FRAC_PI_2, 1.563683723314438),
                1.0,
                3,
                0.0,
                0.5,
                None,
            ),
            b: Part::Box([0.0, 0.0, 0.0], [0.001, 10.0, 0.5]),
            cut_by_hand: 0.649269048293,
            freecads: [
                (0.6492690517464415, 5.6951615356315015, [9, 21, 14]),
                (0.6542690475978148, 14.715143293577038, [13, 29, 18]),
                (0.0002500006261607158, 0.5020090805186858, [6, 12, 8]),
            ],
        },
        OpenCornered {
            seed: 3144421563177351335,
            a: chamfered(
                [0.0, 2.9489087357319193, 3.5386887656229637],
                [1.0, 1.0, 1.0],
                1,
                0.05,
            ),
            b: chamfered(
                [0.0, -2.0176132631773003, 4.538059305438643],
                [11.30505994144946, 4.966511054357286, 1.0],
                1,
                0.05,
            ),
            cut_by_hand: 0.99875,
            freecads: [
                (0.9987500000000001, 5.968210678118655, [8, 18, 12]),
                (57.14420517156205, 150.77177771226155, [14, 34, 22]),
                (0.0, 0.0, [0, 0, 0]),
            ],
        },
        OpenCornered {
            seed: 3017545104478968249,
            a: prism(
                [0.0, 5.0, 5.0],
                (1.4798476209980302, 0.0),
                4.815555726090296,
                3,
                7.403184609707276e-5,
                9.617246627260412,
                Some((0.10042822685098683, 0.42622270882135427)),
            ),
            b: prism(
                [7.2855473509967705, 5.0, -0.35461982655522484],
                (0.8388038560175244, FRAC_PI_2),
                7.628278884642106,
                7,
                0.0,
                7.320182299033876,
                Some((0.34193527105638005, 0.0)),
            ),
            cut_by_hand: 155.704013386,
            freecads: [
                (155.70400959076517, 247.70982540625164, [9, 21, 14]),
                (1321.3219114573124, 778.7187395814535, [16, 42, 28]),
                (134.0073141748279, 190.94715760093783, [8, 18, 12]),
            ],
        },
        OpenCornered {
            seed: 2344755323117319060,
            a: Part::Box([0.0, 0.0, 0.0], [6.80520619904638, 8.56842359998027, 0.001]),
            b: prism(
                [0.0, 0.0, 0.0],
                (0.0, 0.0),
                6.357853689290589,
                4,
                0.9651468407232524,
                0.5,
                Some((0.0340718654974236, PI)),
            ),
            cut_by_hand: 0.0380988155039,
            freecads: [
                (0.03809881616101994, 76.22823714493953, [8, 18, 12]),
                (40.46040222365865, 255.8874117081105, [13, 31, 20]),
                (0.020211073237621023, 40.44027593659728, [6, 12, 8]),
            ],
        },
        OpenCornered {
            seed: 1916474990586115958,
            a: prism(
                [0.0, 0.0, 0.0],
                (0.0, 0.0),
                7.478741693256408,
                8,
                0.27076350043801645,
                0.5,
                Some((0.0004951184246447931, 0.0)),
            ),
            b: Part::Box([0.0, 0.0, 0.0], [10.0, 10.001487227730363, 0.001]),
            cut_by_hand: 79.0596456037,
            freecads: [
                (79.05964573897565, 339.2951865530561, [13, 33, 22]),
                (79.1596605772962, 460.2378829323995, [17, 44, 29]),
                (0.039549599698421, 79.12457113949893, [7, 15, 10]),
            ],
        },
        OpenCornered {
            seed: 15500142683976736971,
            a: prism(
                [5.0, 0.0, 5.0],
                (0.0, 0.0),
                4.800588837144608,
                3,
                0.8762477680469248,
                0.5,
                Some((0.05090229383858643, PI)),
            ),
            b: Part::Box([0.0, 0.0, 5.0], [6.204190114326679, 10.0, 0.001]),
            cut_by_hand: 14.9573613701,
            freecads: [
                (14.9573613700537, 72.35230036577822, [8, 18, 12]),
                (15.019403322554123, 173.9978059614902, [12, 28, 18]),
                (0.011229457615517703, 22.473150847657344, [6, 12, 8]),
            ],
        },
        OpenCornered {
            seed: 17663671941991075120,
            a: Part::Box([0.0, 0.0, 0.0], [10.0, 10.0, 0.001]),
            b: prism(
                [5.0, 0.0, 0.0],
                (FRAC_PI_2, 1.585726996508415),
                1.0,
                3,
                0.0,
                0.5,
                None,
            ),
            cut_by_hand: 0.0994248521752,
            freecads: [
                (0.09942485217501609, 198.89200430540083, [11, 26, 17]),
                (0.7484055738246442, 204.08153538695458, [14, 35, 23]),
                (0.0005751478249840337, 1.1537510103482638, [7, 14, 9]),
            ],
        },
        OpenCornered {
            seed: 3685741433609981793,
            a: Part::Box([5.0, -4.280128797562961, 5.0], [10.0, 0.5, 0.001]),
            b: prism(
                [0.0, -4.155375684324004, 5.0],
                (0.01975488751861813, FRAC_PI_2),
                5.835040107200141,
                5,
                0.9999098429936433,
                0.5,
                None,
            ),
            cut_by_hand: 0.0047117867973,
            freecads: [
                (0.0046716806965923655, 9.474148591651042, [10, 22, 14]),
                (40.481312214953604, 188.46825538675137, [14, 37, 24]),
                (0.00028345605322526807, 0.607838790703615, [8, 16, 10]),
            ],
        },
        OpenCornered {
            seed: 15068936215194252466,
            a: Part::Box(
                [-9.366525145979628, 0.0, -9.1059423564985],
                [10.0, 10.732304516115962, 10.0],
            ),
            b: prism(
                [0.0, 0.0, 0.0],
                (2.825651793749253, 2.0824893510129447),
                6.1625747564485405,
                6,
                0.06463860381469258,
                11.39005885044131,
                Some((0.019583235018496164, FRAC_PI_2)),
            ),
            cut_by_hand: 644.166004972,
            freecads: [
                (644.1660161532706, 561.5831627677064, [11, 27, 18]),
                (1768.0002440699166, 900.1891599537836, [17, 45, 30]),
                (429.064446208911, 347.6319295975226, [8, 18, 12]),
            ],
        },
        OpenCornered {
            seed: 18205176440606616310,
            a: prism(
                [0.0, 0.0, 5.0],
                (3.13632471766402, 0.0),
                1.0,
                3,
                0.0,
                0.5,
                None,
            ),
            b: Part::Box([0.0, 0.0, 5.0], [10.0, 10.0, 0.001]),
            cut_by_hand: 0.649205661709,
            freecads: [
                (0.6492056617084931, 5.727154371198651, [9, 22, 14]),
                (0.7492056617085044, 204.51262496647604, [13, 33, 21]),
                (0.0002987895417049138, 0.7233376355848212, [7, 13, 8]),
            ],
        },
        OpenCornered {
            seed: 17038594230360244383,
            a: Part::Box(
                [0.0, 0.0, 5.0],
                [14.071445331480886, 14.108091843848912, 0.001],
            ),
            b: prism(
                [0.0, 0.0, 5.0],
                (0.0, 0.0),
                1.0,
                5,
                0.6753180631367793,
                0.5,
                Some((0.07468493631888934, PI)),
            ),
            cut_by_hand: 0.197937526769,
            freecads: [
                (0.19793752678418325, 395.93118294718664, [8, 18, 12]),
                (1.3867581688258657, 403.626611161323, [14, 34, 22]),
                (0.0005837163280707821, 1.1705521750064094, [6, 12, 8]),
            ],
        },
        OpenCornered {
            seed: 15999474167675447242,
            a: Part::Box([0.0, 0.0, 5.0], [10.0, 10.0, 0.001]),
            b: prism(
                [5.0, -4.78909816032527, 0.0],
                (0.0, 0.0),
                5.578936981665735,
                6,
                0.5047600585496965,
                10.070648059425825,
                None,
            ),
            cut_by_hand: 0.0997623804367,
            freecads: [
                (0.09976238043654788, 199.5648149083956, [9, 20, 13]),
                (814.4517128340522, 698.3829293711158, [15, 38, 25]),
                (0.00023761956346491706, 0.4853946848287247, [5, 8, 5]),
            ],
        },
        OpenCornered {
            seed: 14278359496607903683,
            a: prism(
                [0.0, 0.0, 0.0],
                (0.0, 0.0),
                1.0,
                6,
                0.0,
                0.5,
                Some((0.012808539678633076, 0.0)),
            ),
            b: Part::Box([0.0, 0.0, 0.0], [10.0, 10.0, 0.001]),
            cut_by_hand: 1.29838858108,
            freecads: [
                (1.2983887403814753, 8.196655306691547, [11, 26, 17]),
                (1.3983886959505543, 206.9338574045618, [15, 36, 23]),
                (0.0006495250616171478, 1.302418071834652, [6, 12, 8]),
            ],
        },
        OpenCornered {
            seed: 6204778273583774866,
            a: Part::Box(
                [-5.341866569866963, 5.0, 5.0],
                [9.3971658657727, 0.001, 1.9319273910565495],
            ),
            b: prism(
                [8.557596978565094, 0.0, 5.0],
                (FRAC_PI_2, FRAC_PI_2),
                5.619603187258737,
                5,
                0.9696638882270645,
                5.651689215673999,
                None,
            ),
            cut_by_hand: 0.018116177746,
            freecads: [
                (0.015862078796242376, 36.25328597385085, [7, 14, 9]),
                (424.3802152543798, 373.1100738681562, [13, 29, 19]),
                (1.9232194220531454e-05, 0.07697451426515288, [5, 8, 5]),
            ],
        },
        OpenCornered {
            seed: 15674171670305310883,
            a: chamfered(
                [0.0, 0.0, 1.6985670339114936],
                [9.390169552589024, 8.085320024526178, 5.985755188716091],
                2,
                0.4484358042319114,
            ),
            b: Part::Box([0.0, 0.0, 5.0], [10.0, 10.0, 10.0]),
            cut_by_hand: 250.653129932,
            freecads: [
                (250.6543355897129, 267.2341369858059, [6, 12, 8]),
                (1250.6531299318985, 715.3883147768483, [12, 27, 17]),
                (174.67147987686866, 225.7456715060901, [6, 12, 8]),
            ],
        },
        OpenCornered {
            seed: 14575597990495660683,
            a: Part::Box([5.0, 0.0, 0.0], [0.001, 10.0, 10.0]),
            b: prism(
                [5.0, 0.0, 5.0],
                (1.580133963574149, 0.0),
                1.0,
                3,
                0.0,
                0.5,
                None,
            ),
            cut_by_hand: 0.0996093270154,
            freecads: [
                (0.09928377111784038, 199.3186525118378, [11, 25, 16]),
                (0.7491283798534489, 204.3953308632937, [13, 34, 22]),
                (0.00033634878451559304, 0.8402442217289341, [7, 13, 8]),
            ],
        },
        OpenCornered {
            seed: 7320541716841355028,
            a: chamfered(
                [-0.14337022962941218, 1.529792990888643, 4.487931833914644],
                [3.436558662915579, 8.830377007130773, 4.492466099032851],
                9,
                0.3304676072543815,
            ),
            b: prism(
                [5.0, 6.312455248950884, 5.0],
                (2.972062088718983, PI),
                5.5804862442654635,
                4,
                0.18413870499693533,
                0.5,
                None,
            ),
            cut_by_hand: 126.457036377,
            freecads: [
                (126.45710861314352, 198.4951949722168, [11, 29, 19]),
                (157.59893888336467, 267.6349904034187, [17, 41, 27]),
                (7.655670562863508, 40.050118673217256, [7, 14, 9]),
            ],
        },
        OpenCornered {
            seed: 15147340968893784198,
            a: prism(
                [0.0, 5.0, 5.0],
                (FRAC_PI_2, 0.0),
                4.983667811424871,
                3,
                0.6364908110098032,
                7.855508128496878,
                None,
            ),
            b: chamfered(
                [2.608331686735267, 2.037836402665308, 4.159973114716784],
                [1.0, 1.0, 5.169811022737404],
                1,
                0.05,
            ),
            cut_by_hand: 250.153444674,
            freecads: [
                (250.15344467386004, 273.4595158098882, [10, 24, 16]),
                (255.31679343281903, 273.0589567995616, [16, 36, 22]),
                (3.297752031798893, 17.420076495720174, [7, 15, 10]),
            ],
        },
    ]
}

/// What's wrong with one boolean of `case`'s, of the volume `by_hand` and as FreeCAD has it.
fn open_cornered_misses(
    case: &OpenCornered,
    op: BooleanOp,
    by_hand: f64,
    (volume, area, counts): (f64, f64, [u32; 3]),
) -> Vec<String> {
    let flat = match flat_solid_is_closed(&case.a, &case.b, Some(op)) {
        Ok(Some(flat)) => flat,
        // Silico refuses an empty result; FreeCAD's is an empty shape.
        Ok(None) if counts == [0; 3] => return Vec::new(),
        Ok(None) => return vec!["not built, not valid, or empty".into()],
        Err(e) => return vec![e.to_string()],
    };
    let s = &flat.summary;
    let mut misses = Vec::new();
    // Open: else OCCT closes its corners now, and the property's bounds can go back to
    // rounding's.
    if flat.open == 0.0 {
        misses.push("its corners closed".into());
    }
    if relative_error(s.volume, volume) > 1e-11
        || relative_error(s.area, area) > 1e-11
        || [s.faces, s.edges, s.vertices] != counts
    {
        misses.push(format!("{s:?}, FreeCAD's {volume}, {area}, {counts:?}"));
    }
    // Off by no more than its open corners cost: each face's area, off by at most that, over
    // the solid's height across it. On a plate 0.001 thick that can be more than there is of
    // it, and FreeCAD's volume is what holds it.
    let [low, high] = s.bounds.unwrap();
    let across = norm(sub(high, low));
    let cost = 2.0 * flat.open * across * across / 3.0;
    if (s.volume - by_hand).abs() > cost + 1e-9 {
        misses.push(format!(
            "volume {}, by hand {by_hand}, {cost:e} allowed",
            s.volume
        ));
    }
    // Three of them have a face that measures below nothing, by its plate's open corners, and
    // the core refuses each one's description, naming the face.
    let refused = flat.description.validate(1).err().map(|e| e.problem);
    let below_nothing = match (case.seed, op) {
        (3685741433609981793, BooleanOp::Cut) => Some("Face6's area is -0.0000300714"),
        (3685741433609981793, BooleanOp::Common) => Some("Face8's area is -0.0000300714"),
        (18205176440606616310, BooleanOp::Common) => Some("Face7's area is -0.0000949103"),
        _ => None,
    };
    let as_expected = match (&refused, below_nothing) {
        (Some(refused), Some(says)) => refused.contains(says),
        (None, None) => true,
        _ => false,
    };
    if !as_expected {
        misses.push(format!("its description's refusal: {refused:?}"));
    }
    misses
}

#[test]
fn max_tolerance_reads_the_shapes_own() {
    // OCCT makes a box at its confusion. The flat solids' ends are held to their solids'
    // tolerance, so one read as anything larger would let any end pass.
    let block = make(&Primitive::Box {
        dx: 1.0,
        dy: 1.0,
        dz: 1.0,
    });
    assert_eq!(max_tolerance(&block.unwrap()).unwrap(), CONFUSION);
}

#[test]
fn booleans_occt_leaves_a_corner_of_open_are_freecads_and_off_by_no_more_than_it_costs() {
    let mut wrong = Vec::new();
    for case in open_cornered() {
        let [a, b] = [&case.a, &case.b].map(|p| summarize(&build(p).unwrap()).unwrap().volume);
        let by_hand = [
            (BooleanOp::Cut, case.cut_by_hand),
            (BooleanOp::Fuse, b + case.cut_by_hand),
            (BooleanOp::Common, a - case.cut_by_hand),
        ];
        for ((op, by_hand), freecads) in by_hand.into_iter().zip(case.freecads) {
            for miss in open_cornered_misses(&case, op, by_hand, freecads) {
                wrong.push(format!("{} {op:?}: {miss}", case.seed));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn bsplines_beziers_extrusions_and_revolutions_are_each_their_kind_with_their_poles() {
    // curves_and_surfaces.brep (the fixtures' README), each element as FreeCAD 1.1.3 types
    // it (`type(Face.Surface)`, `type(Edge.Curve)`, its `Degree` and `NbPoles`, its
    // `Length`), in order; straight where it's a line or has two poles (FreeCAD's
    // de14265ba7).
    let shape = from_text_brep(&fixture("curves_and_surfaces.brep")).unwrap();
    let d = described(&shape);
    let faces: Vec<&Surface> = d.faces.iter().map(|f| &f.surface).collect();
    // The Bézier square's and the revolved Bézier's areas, as FreeCAD's Face.Area (OCCT's
    // default integration) and a composite Gauss integration of |Su × Sv| (#121's review)
    // agree.
    for (face, area) in [(1, 1.0), (3, 8.35476640348216)] {
        assert_close("a face's area", d.faces[face].area, area, 1e-9);
    }
    // The ruled surface is the cubic B-spline (3.2682882396736437 long, FreeCAD's Edge.Length,
    // which an independent Gauss integration agrees with to 2.5e-13) extruded 2 at right
    // angles to its plane: 2 × that = 6.536576479347287 by hand. Before patch 0004, OCCT's
    // precise integration gave 6.53657440325774, 3.2e-7 short (docs/ports/measure.md).
    assert_close(
        "the ruled face's area",
        d.faces[0].area,
        2.0 * 3.268_288_239_673_643_7,
        1e-12,
    );
    // The extruded B-spline's is, by hand, its curve's length (4.4040558735524487, a
    // Gauss–Legendre integration per knot span, agreeing with FreeCAD's Edge.Length) times
    // the 2 it's extruded. Before patch 0004, OCCT's precise integration gave
    // 8.83202504977072, 0.27% over (docs/ports/measure.md); extruded_bsplines.rs pins it
    // and the fixture's whole prism.
    assert_close(
        "the extruded B-spline's area",
        d.faces[2].area,
        2.0 * 4.404_055_873_552_449,
        1e-12,
    );
    assert_eq!(
        faces,
        [
            &Surface::Bspline,
            &Surface::Bezier,
            &Surface::Extrusion,
            &Surface::Revolution
        ]
    );
    let bezier = |degree, poles| EdgeCurve::Bezier { degree, poles };
    let bspline = |degree, poles| EdgeCurve::Bspline { degree, poles };
    let want = [
        (bezier(1, 2), 5.0),
        (bezier(2, 3), 2.29558714939),
        (bspline(1, 2), 4.0),
        (bspline(3, 5), 4.40405587355),
        (bspline(3, 4), 3.26828823967),
        (bspline(1, 2), 2.0),
        (bspline(3, 4), 3.26828823967),
        (bspline(1, 2), 2.0),
        (bezier(1, 2), 1.0),
        (bezier(1, 2), 1.0),
        (bezier(1, 2), 1.0),
        (bezier(1, 2), 1.0),
        (EdgeCurve::Line, 2.0),
        (EdgeCurve::Line, 2.0),
        (bspline(3, 5), 4.40405587355),
        (bspline(3, 5), 4.40405587355),
    ];
    for (i, (e, (curve, length))) in d.edges.iter().zip(&want).enumerate() {
        let what = format!("Edge{}", i + 1);
        assert_eq!(&e.curve, curve, "{what}");
        assert_close(&what, e.length, *length, 1e-11);
        let straight = matches!(
            curve,
            EdgeCurve::Line
                | EdgeCurve::Bezier { poles: 2, .. }
                | EdgeCurve::Bspline { poles: 2, .. }
        );
        assert_eq!(e.curve.is_straight(), straight, "{what}");
    }
    // Then the turn's two arcs, of radius 2 (the Bézier's ends are 2 from the x axis), a
    // quarter turn, so π long; and the turned Bézier at each end.
    assert_eq!(d.edges.len(), 20);
    // FreeCAD's Edge17 and Edge18: circles of radius 2 about (0, 20, 0) and (2, 20, 0).
    for (e, centre) in d.edges[16..18]
        .iter()
        .zip([[0.0, 20.0, 0.0], [2.0, 20.0, 0.0]])
    {
        let EdgeCurve::Circle { axis, radius } = &e.curve else {
            panic!("{e:?}")
        };
        assert_close("a turned end's radius", *radius, 2.0, 1e-12);
        assert_point("a turned end's centre", axis.origin, centre, 1e-12);
        assert_close("a turned end's arc", e.length, std::f64::consts::PI, 1e-11);
    }
    for e in &d.edges[18..] {
        assert_eq!(e.curve, bezier(2, 3));
        assert_close("a turned Bézier", e.length, 2.29558714939, 1e-11);
    }
}

#[test]
fn offsets_parabolas_and_hyperbolas_are_each_their_kind() {
    // offsets_and_conics.brep (the fixtures' README): FreeCAD 1.1.3 types its face an
    // OffsetSurface (of area 4.67901767573915, its Face.Area) and its edges, in order, four
    // BSplineCurves (the offset face's boundary), a Parabola, a Hyperbola, and an OffsetCurve,
    // with those lengths (Edge.Length).
    let shape = from_text_brep(&fixture("offsets_and_conics.brep")).unwrap();
    let d = described(&shape);
    assert_eq!(d.faces.len(), 1);
    assert_eq!(d.faces[0].surface, Surface::Offset);
    // To the integration's precision (MEASURE_PRECISION, 1e-9).
    assert_close(
        "the offset face's area",
        d.faces[0].area,
        4.67901767573915,
        1e-9,
    );
    let lengths = [
        2.107133381923591,
        2.171824276612882,
        2.107133381923591,
        2.171824276612882,
        4.591174298809582,
        3.3078924645266357,
        4.674293906728582,
    ];
    assert_eq!(d.edges.len(), lengths.len());
    for (i, (e, length)) in d.edges.iter().zip(lengths).enumerate() {
        let what = format!("Edge{}", i + 1);
        assert_close(&what, e.length, length, 1e-9);
        assert!(!e.curve.is_straight(), "{what}");
    }
    for e in &d.edges[..4] {
        assert!(matches!(e.curve, EdgeCurve::Bspline { .. }), "{e:?}");
    }
    assert_eq!(d.edges[4].curve, EdgeCurve::Parabola);
    assert_eq!(d.edges[5].curve, EdgeCurve::Hyperbola);
    assert_eq!(d.edges[6].curve, EdgeCurve::Offset);
}

// ---------------------------------------------------------------------------------------
// Descriptions made in the rebuild (M4.4), on real workers.

/// Every document Silico keeps as a fixture: the golden ones and the oracle's sketch
/// features (pads, pockets, revolves and grooves about their axes, cones from a point,
/// fillets and chamfers), rebuilt on a pool of two workers.
#[test]
fn every_fixture_documents_solids_are_described_in_the_rebuild_as_their_maps_name_them() {
    // Each built feature's description, made a batch at a time on whichever worker of the
    // pool was free, is the one a worker of its own gives for the same shape, value for
    // value; it holds as many of each kind as its summary counts and its element map names;
    // and `elements` names every element of it. A description the core refuses (a value out
    // of range for a cone's apex, a sphere's pole, a seam) would leave the solid undescribed,
    // its summary standing (so no drift), and fail here as not described.
    use silico_core::document::{Checked, FeatureId, read};
    use silico_core::elements::elements;
    use silico_core::fake::FakeSketches;
    use silico_core::kernel::ElementKind;
    use silico_core::pool::KernelPool;
    use silico_core::recompute::{FeatureOutcome, Recompute, RunOutcome};
    use std::time::Duration;

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let documents = [
        "tests/golden/example.silico",
        "tests/golden/chamfered-box.silico",
        "tests/golden/fused-boxes.silico",
        "tests/golden/plate-with-boss.silico",
        "tests/golden/plate-with-holes.silico",
        "tests/golden/pointed-cone.silico",
        "tests/oracle/sketch-features.silico",
    ];
    let engine = Recompute::new(KernelPool::start_workers(Path::new(WORKER), 2).unwrap())
        .with_sketches(FakeSketches::new());
    let mut worker = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let mut solids = 0;
    for document in documents {
        let text = std::fs::read(root.join(document)).unwrap();
        let checked = Checked::new(read(&text).unwrap()).unwrap();
        let model = match engine.start(checked).wait_timeout(Duration::from_secs(300)) {
            Ok(Ok(RunOutcome::Published(model))) => model,
            Ok(other) => panic!("{document}: {other:?}"),
            Err(_) => panic!("{document}: the rebuild took more than five minutes"),
        };
        assert!(model.drift().is_empty(), "{document}: {:?}", model.drift());
        for (id, outcome) in model.features() {
            let FeatureOutcome::Built { built, .. } = outcome else {
                continue;
            };
            let what = format!("{document} {id}");
            let described = model
                .description(&FeatureId::new(id.as_str()).unwrap())
                .unwrap_or_else(|| panic!("{what}: not described"));
            assert_eq!(described, &worker.describe(&built.shape).unwrap(), "{what}");
            let summary = built.summary().unwrap();
            let counts = [
                described.faces.len(),
                described.edges.len(),
                described.vertices.len(),
            ];
            assert_eq!(
                counts,
                [summary.faces, summary.edges, summary.vertices].map(|n| n as usize),
                "{what}"
            );
            let map = model.element_map(id).unwrap();
            assert_eq!(
                counts,
                [ElementKind::Face, ElementKind::Edge, ElementKind::Vertex].map(|k| map.count(k)),
                "{what}"
            );
            let listed = elements(map, described.clone()).unwrap();
            assert_eq!(listed.len(), counts.iter().sum::<usize>(), "{what}");
            solids += 1;
        }
    }
    // Enough solids that the fixtures' cones, revolves, and grooves are among them.
    assert!(solids > 100, "{solids}");
}
