//! M6.10 on the real kernel: shells rebuilt through the document (docs/ports/shell.md, §7,
//! and docs/roadmap/m6-features.md, M6.10). The cube's 3,392, and its side and join each
//! changing the result; a pad's top face, removed by name, found again after the pad's
//! length changes, and `reference_broken` with candidates once an edit splits it; a fillet
//! on an inside edge, named from the offset faces it joins, surviving a change of thickness;
//! each refusal of the rebuild OCCT comes to, with its code, parameter, and elements; a
//! fillet between curved faces (a B-spline face) shelled with the intersection join, which
//! the kernel's offset check must not refuse (shell.md's open question); and the M6 review's
//! P15-H, lofts' B-spline walls and a sweep's trimmed cylinders shelled where OCCT carries
//! their offsets past their surfaces' ends, built as FreeCAD builds them, and an offset
//! nearer than the thickness still refused. Every volume and area is worked by hand, or is
//! FreeCAD's. Sketches are solved as stored, by the fake sketch solver.

use super::close::assert_close;
use super::numbers::relative_error;
use super::pattern_docs::{self, SOLID, down, failure, map, names, polar, summary, up, with};
use super::shells::{TOP, block, shell, side};
use super::sweeps::{circles, id, pad, pocket, rectangle};

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::elements::{Geometry, elements};
use silico_core::fake::FakeSketches;
use silico_core::kernel::{ElementKind, KernelWorker, Surface};
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(300);

fn engine() -> Recompute<KernelPool> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    Recompute::new(pool).with_sketches(FakeSketches::new())
}

fn built(features: &[String]) -> Arc<Model> {
    pattern_docs::published(&engine(), features, HANG)
}

/// The 20 mm cube padded from a square, shelled by `h0000001` as `faces`, `thickness`,
/// `direction`, and `join` say.
fn cube_shell(faces: &[&str], thickness: &str, direction: &str, join: &str) -> Vec<String> {
    with(
        block(20.0, "20"),
        &[shell(
            "h0000001", "p0000001", faces, thickness, direction, join,
        )],
    )
}

#[track_caller]
fn assert_counts(model: &Model, feature: &str, counts: [u32; 3]) {
    let s = summary(model, feature);
    assert_eq!([s.faces, s.edges, s.vertices], counts, "{feature}");
}

#[test]
fn the_cubes_shell_is_3392_through_the_document_and_its_side_and_join_each_change_it() {
    // docs/ports/shell.md, §2, by hand. Inward, the cube's every edge is convex, so the
    // offset faces meet and either join gives 8,000 − 16 · 16 · 18 = 3,392, its area the
    // outside's 2,000, the inside's 4 · 16 · 18 + 16 · 16 = 1,408, and the rim's 400 − 256
    // = 144: 3,552. Outward with the intersection join, 24 · 24 · 22 − 8,000 = 4,672, its
    // area 2,000 inside, 4 · 24 · 22 + 24 · 24 = 2,688 outside, and the rim's 576 − 400 =
    // 176: 4,864. Outward with the arc join, five slabs 2 thick (4,000), eight quarter
    // tubes r 2, 20 long (160π), and four eighth balls (16π/3): 4,000 + 496π/3.
    for (direction, join, volume, area, counts) in [
        ("inside", "arc", 3392.0, Some(3552.0), [11, 24, 16]),
        ("inside", "intersection", 3392.0, Some(3552.0), [11, 24, 16]),
        (
            "outside",
            "intersection",
            4672.0,
            Some(4864.0),
            [11, 24, 16],
        ),
        (
            "outside",
            "arc",
            4000.0 + 496.0 * PI / 3.0,
            None,
            [23, 48, 28],
        ),
    ] {
        let model = built(&cube_shell(&[TOP], "2", direction, join));
        let s = summary(&model, "h0000001");
        assert_close(
            &format!("{direction} {join} volume"),
            s.volume,
            volume,
            1e-9,
        );
        if let Some(area) = area {
            assert_close(&format!("{direction} {join} area"), s.area, area, 1e-9);
        }
        assert_counts(&model, "h0000001", counts);
    }
}

#[test]
fn a_pads_top_face_removed_by_name_is_found_again_after_the_pads_length_changes() {
    // The pad 20 × 20 × L, its top removed and 2 inward: 400L − 16 · 16 · (L − 2), by
    // hand, at each length: the same name finds the top each time.
    for (length, volume) in [("20", 3392.0), ("30", 4832.0), ("12", 2240.0)] {
        let model = built(&with(
            block(20.0, length),
            &[shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc")],
        ));
        assert_close(
            &format!("L = {length}"),
            summary(&model, "h0000001").volume,
            volume,
            1e-9,
        );
    }
}

/// A 20 mm cube padded down from the xy plane (its top, the profile's own face, at z = 0),
/// a pocket 2 deep down into its top of `cut` (`[x, y, w, h]` on xy), and a shell of the
/// pocket's solid removing the cube's top, 1 inward with the arc join.
fn cut_top(cut: [f64; 4]) -> Vec<String> {
    let [x, y, w, h] = cut;
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 20.0, 20.0),
        pad("p0000001", None, "s0000001", &down("20")),
        rectangle("s0000002", "xy", [x, y], w, h),
        pocket(
            "q0000001",
            "p0000001",
            "s0000002",
            r#"{"type": "one_side", "length": 2, "reversed": false}"#,
        ),
        shell(
            "h0000001",
            "q0000001",
            &["p0000001.pad.Face(M s0000001.sketch.Face1)"],
            "1",
            "inside",
            "arc",
        ),
    ]
}

#[test]
fn a_top_face_an_edit_splits_is_reference_broken_with_its_pieces_as_candidates() {
    // A notch 3 × 4, 2 deep, cut into the top at its x = 0 edge leaves the top one face,
    // the pocket's bite of it, keeping its name (N7): the shell builds. (A hole inside the
    // top would leave its walls joined to nothing kept, which OCCT refuses as
    // NotConnectedShell.) By hand, everything of the solid (8,000 − 24) within 1 of a face
    // kept: its cavity is the cube shrunk by 1 on its five kept sides, 18 · 18 · 19, less
    // the notch's neighbourhood within 1 past x = 1 (the arc join rounds its inner edges):
    // for x from 1 to 3 a section of 6 · 3 less two corners' 1 − π/4, 2 long, 32 + π; and
    // the end past x = 3, each section at 3 + s the notch's 4 × 2 grown by ρ = √(1 − s²),
    // its two corners rounded, 8 + 8ρ + (π/2)ρ², integrated over s from 0 to 1, 8 + 2π +
    // π/3. So 7,976 − 6,156 + 40 + 10π/3 = 1,860 + 10π/3.
    let model = built(&cut_top([-1.0, 8.0, 4.0, 4.0]));
    assert_close(
        "the notched top shelled",
        summary(&model, "h0000001").volume,
        1860.0 + 10.0 * PI / 3.0,
        1e-9,
    );
    // The notch made a slot across the top: the top is two faces, neither of them the top,
    // so the name breaks, loudly, each piece a candidate, none taken for it.
    let model = built(&cut_top([9.0, -1.0, 2.0, 22.0]));
    let Some(FeatureOutcome::Broken { errors, total }) = model.outcome(&id("h0000001")) else {
        panic!("{:?}", model.outcome(&id("h0000001")));
    };
    assert_eq!(*total, 1);
    let error = &errors[0];
    assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
    assert_eq!(error.feature(), Some("h0000001"));
    assert_eq!(error.parameter(), Some("faces.0"));
    let pieces: Vec<String> = names(&map(&model, "q0000001"))
        .into_iter()
        .filter(|(kind, name)| {
            *kind == ElementKind::Face
                && name.contains("p0000001.pad.Face(M s0000001.sketch.Face1)")
        })
        .map(|(_, name)| name)
        .collect();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    for piece in &pieces {
        assert!(error.candidates().contains(piece), "{piece}: {error:?}");
    }
}

/// The inside's vertical edge at the corner of the offsets of the square's sides na000001
/// (y = 0) and na000002 (x = 20), as `model`'s shell names it: from the two faces it bounds.
fn inside_corner(model: &Model) -> String {
    let edges: Vec<String> = names(&map(model, "h0000001"))
        .into_iter()
        .filter(|(kind, name)| {
            *kind == ElementKind::Edge
                && name.starts_with("h0000001.shell.Edge(U ")
                && name.contains(&format!("h0000001.shell.Face(G {})", side("na000001")))
                && name.contains(&format!("h0000001.shell.Face(G {})", side("na000002")))
        })
        .map(|(_, name)| name)
        .collect();
    assert_eq!(edges.len(), 1, "{edges:?}");
    edges[0].clone()
}

#[test]
fn a_fillet_on_an_inside_edge_survives_a_change_of_thickness() {
    // The inside's vertical edge at (20 − t, t), named from the two offset faces it joins,
    // whatever t: rounded r 1, it adds (1 − π/4) · 1² · (20 − t) (a concave edge, square
    // to the floor and the rim at its ends), its fillet a cylinder r 1 about (19 − t, t + 1).
    let t2 = built(&cube_shell(&[TOP], "2", "inside", "arc"));
    let edge = inside_corner(&t2);
    let fillet = format!(
        r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "h0000001", "edges": ["{edge}"], "radius": 1}}"#
    );
    for (t, shelled) in [
        (2.0, 8000.0 - 16.0 * 16.0 * 18.0),
        (3.0, 8000.0 - 14.0 * 14.0 * 17.0),
    ] {
        let model = built(&with(
            cube_shell(&[TOP], &format!("{t}"), "inside", "arc"),
            std::slice::from_ref(&fillet),
        ));
        // The name written for t = 2 is the edge's name at t = 3 too.
        assert_eq!(inside_corner(&model), edge, "t = {t}");
        assert_close(
            &format!("t = {t}"),
            summary(&model, "f0000001").volume,
            shelled + (1.0 - PI / 4.0) * (20.0 - t),
            1e-9,
        );
        let f = id("f0000001");
        let listed = elements(
            model.element_map(&f).unwrap(),
            model.description(&f).unwrap().clone(),
        )
        .unwrap();
        let rounds: Vec<_> = listed
            .iter()
            .filter(|e| e.name.to_string().starts_with("f0000001.fillet.Face(G "))
            .collect();
        assert_eq!(rounds.len(), 1, "{rounds:?}");
        let Geometry::Face(face) = &rounds[0].geometry else {
            panic!("{:?}", rounds[0]);
        };
        let Surface::Cylinder { axis, radius } = &face.surface else {
            panic!("{face:?}");
        };
        assert_close("radius", *radius, 1.0, 1e-9);
        assert_eq!(axis.direction.map(f64::abs), [0.0, 0.0, 1.0], "{axis:?}");
        assert_close("axis x", axis.origin[0], 19.0 - t, 1e-9);
        assert_close("axis y", axis.origin[1], t + 1.0, 1e-9);
    }
}

#[test]
fn a_cylinder_shelled_past_its_curvature_is_refused_naming_its_side() {
    // shell.md, §2: a cylinder r 5, 10 tall, its top removed, 6 inward: OCCT builds its
    // side's offset 4 from it, a valid solid of the wrong shape; refused, naming the side.
    let features = vec![
        circles("s0000001", "xy", &[([0.0, 0.0], 5.0)]),
        pad("p0000001", None, "s0000001", &up("10")),
        shell("h0000001", "p0000001", &[TOP], "6", "inside", "arc"),
    ];
    let error = failure(&built(&features), "h0000001");
    let wall = "p0000001.pad.Face(G s0000001.sketch.Edge.ca000001)";
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(
        error.message(),
        format!(
            "the shell can't make a wall 6 mm thick inside {wall} (its offset lies 4 mm from it): the thickness passes the face's curvature"
        )
    );
    assert_eq!(error.parameter(), Some("thickness"));
    assert_eq!(error.elements(), [wall]);
    assert_eq!(
        error.suggestion(),
        Some(
            "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to outside"
        )
    );
}

#[test]
fn the_rebuilds_refusals_say_their_codes_and_none_names_a_face_occt_doesnt() {
    // shell.md, §2: a wall past the cube's middle offsets nothing; walls that meet are an
    // invalid solid; every face removed leaves none to offset.
    let error = failure(
        &built(&cube_shell(&[TOP], "11", "inside", "arc")),
        "h0000001",
    );
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(
        error.message(),
        "the shell offsets no face of p0000001's solid: OCCT gave it back unchanged"
    );
    assert_eq!(error.parameter(), None);
    assert!(error.elements().is_empty());

    let error = failure(
        &built(&cube_shell(&[TOP], "10", "inside", "arc")),
        "h0000001",
    );
    assert_eq!(error.code(), ErrorCode::InvalidResult, "{error:?}");
    assert_eq!(
        error.message(),
        "the kernel's shell of p0000001's solid isn't a valid solid"
    );
    assert!(error.elements().is_empty());

    let every = [
        TOP.to_owned(),
        "p0000001.pad.Face(M s0000001.sketch.Face1)".to_owned(),
        side("na000001"),
        side("na000002"),
        side("na000003"),
        side("na000004"),
    ];
    let every: Vec<&str> = every.iter().map(String::as_str).collect();
    let error = failure(
        &built(&cube_shell(&every, "2", "inside", "arc")),
        "h0000001",
    );
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.parameter(), Some("faces"));
}

/// The 20 mm cube with its bottom edges rounded r 3 (`f0000001`, by their names: the
/// profile's sides, which the pad keeps as its bottom's edges), shelled by `h0000001`.
fn filleted_cube_shell(thickness: &str, join: &str) -> Vec<String> {
    let edges: Vec<String> = ["na000001", "na000002", "na000003", "na000004"]
        .iter()
        .map(|line| format!("\"p0000001.pad.Edge(M s0000001.sketch.Edge.{line})\""))
        .collect();
    with(
        block(20.0, "20"),
        &[
            format!(
                r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "p0000001", "edges": [{}], "radius": 3}}"#,
                edges.join(", ")
            ),
            shell("h0000001", "f0000001", &[TOP], thickness, "inside", join),
        ],
    )
}

#[test]
fn a_filleted_cube_shells_within_its_fillets_and_refuses_past_them_with_what_to_try() {
    // shell.md, §2: 2 inward, the fillets take (1 − π/4)r²L an edge less r³(5/3 − π/2) at
    // each mitred corner: 540 − 126π outside (r 3), 172/3 − 14π from the 16 × 16 × 18
    // cavity (r 1): 2,909⅓ + 112π.
    let model = built(&filleted_cube_shell("2", "arc"));
    assert_close(
        "the filleted cube shelled",
        summary(&model, "h0000001").volume,
        2909.0 + 1.0 / 3.0 + 112.0 * PI,
        1e-9,
    );
    // 4 inward, past the fillets' radius: OCCT's offset stops, with either join; what to
    // try names a fillet's radius.
    for join in ["arc", "intersection"] {
        let error = failure(&built(&filleted_cube_shell("4", join)), "h0000001");
        assert_eq!(error.code(), ErrorCode::KernelFailed, "{join}: {error:?}");
        assert_eq!(
            error.message(),
            "the kernel couldn't shell f0000001's solid: OCCT's offset stopped (UnknownError)",
            "{join}"
        );
        assert_eq!(
            error.suggestion(),
            Some(
                "try another thickness, or remove fewer faces: a wall as thick as, or thicker than, a fillet's radius, or than a face is wide, can't be offset, nor can one a few nanometres thin"
            )
        );
    }
}

/// A cylinder r 10, 20 tall, on z (`p0000001`), and a boss r 4 along x from its axis to x =
/// 15, 10 up (`p0000002`, sketched on yz), the edges where their sides meet (three pieces of
/// one curve) rounded r 1 (`f0000001`): a fillet between two curved faces, a B-spline
/// surface, tangent to both.
fn bossed_cylinder() -> Vec<String> {
    let base = vec![
        circles("s0000001", "xy", &[([0.0, 0.0], 10.0)]),
        pad("p0000001", None, "s0000001", &up("20")),
        circles("s0000002", "yz", &[([0.0, 10.0], 4.0)]),
        pad("p0000002", Some("p0000001"), "s0000002", &up("15")),
    ];
    let rims = between_cylinders(&built(&base), "p0000002");
    assert_eq!(rims.len(), 3, "{rims:?}");
    with(base, &[rounded("p0000002", &rims)])
}

/// A cylinder r 10, 20 tall, on z (`p0000001`), a hole r 4 through its side along x, 10 up
/// (`q0000001`, sketched on yz, through all toward −x), and the hole's rim (a convex edge
/// between two cylinders) rounded r 1 (`f0000001`): a B-spline fillet.
fn holed_cylinder() -> Vec<String> {
    let base = vec![
        circles("s0000001", "xy", &[([0.0, 0.0], 10.0)]),
        pad("p0000001", None, "s0000001", &up("20")),
        circles("s0000002", "yz", &[([0.0, 10.0], 4.0)]),
        pocket(
            "q0000001",
            "p0000001",
            "s0000002",
            r#"{"type": "through_all", "reversed": false}"#,
        ),
    ];
    let rims = between_cylinders(&built(&base), "q0000001");
    assert_eq!(rims.len(), 1, "{rims:?}");
    with(base, &[rounded("q0000001", &rims)])
}

/// The edges of `feature`'s solid where the cylinder's side meets the second sketch's
/// circle's face, by name.
fn between_cylinders(model: &Model, feature: &str) -> Vec<String> {
    names(&map(model, feature))
        .into_iter()
        .filter(|(kind, name)| {
            *kind == ElementKind::Edge
                && name.contains("s0000001.sketch.Edge.ca000001")
                && name.contains("s0000002.sketch.Edge.ca000001")
        })
        .map(|(_, name)| name)
        .collect()
}

/// Fillet `f0000001` of `base`'s `edges`, r 1.
fn rounded(base: &str, edges: &[String]) -> String {
    let edges: Vec<String> = edges.iter().map(|edge| format!("\"{edge}\"")).collect();
    format!(
        r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "{base}", "edges": [{}], "radius": 1}}"#,
        edges.join(", ")
    )
}

/// Asserts each of the fillet's own faces is a B-spline surface.
#[track_caller]
fn assert_bspline_fillet(model: &Model) {
    let f = id("f0000001");
    let listed = elements(
        model.element_map(&f).unwrap(),
        model.description(&f).unwrap().clone(),
    )
    .unwrap();
    let blends: Vec<_> = listed
        .iter()
        .filter(|e| e.name.to_string().starts_with("f0000001.fillet.Face("))
        .collect();
    assert!(!blends.is_empty());
    for blend in &blends {
        let Geometry::Face(face) = &blend.geometry else {
            panic!("{blend:?}");
        };
        assert!(matches!(face.surface, Surface::Bspline), "{blend:?}");
    }
}

#[test]
fn a_fillet_between_curved_faces_shelled_with_the_intersection_join_is_built_as_freecad_builds_it()
{
    // shell.md's open question: a B-spline face's offset is measured against its surface
    // as built, so an offset the intersection join extends past its domain could be taken
    // for one off its face. The hole's rounded rim, a B-spline, shelled with the
    // intersection join, its top removed, inward and outward, 0.5 and 1 thick: each a
    // valid shell, built, its volume FreeCAD 1.1.3's (Part.makeThickness of the same
    // cylinder, hole, and fillet, join 2, tolerance 1e-7, run on the CI VM 2026-12-03;
    // every one valid). Its fillet is a B-spline approximation of the rolling ball, its
    // volume FreeCAD's to 1e-5, so the shells' are held to that.
    let base = built(&holed_cylinder());
    assert_bspline_fillet(&base);
    assert_close(
        "the rounded hole",
        summary(&base, "f0000001").volume,
        5779.4764356018,
        1e-5,
    );
    for (thickness, direction, freecad) in [
        ("0.5", "inside", 872.5904702634),
        ("1", "inside", 1701.5087752917),
        ("0.5", "outside", 919.3889713802),
        ("1", "outside", 1888.7354865374),
    ] {
        let model = built(&with(
            holed_cylinder(),
            &[shell(
                "h0000001",
                "f0000001",
                &[TOP],
                thickness,
                direction,
                "intersection",
            )],
        ));
        assert_close(
            &format!("{thickness} {direction}"),
            summary(&model, "h0000001").volume,
            freecad,
            1e-5,
        );
    }
}

#[test]
fn the_intersection_join_beside_a_fillet_tangent_to_its_faces_stops_in_occt_as_in_freecad() {
    // OCCT's intersection join can't extend faces a fillet meets tangentially: the boss's
    // rounded root and the filleted cube, shelled with it, stop in OCCT (UnknownError),
    // and FreeCAD 1.1.3's makeThickness of the same, join 2, says "BRep_API: command not
    // done" (the CI VM, 2026-12-03). The arc join builds both, FreeCAD's volumes: the
    // boss's 1,557.103080 inward 1, the cube's 2,909⅓ + 112π (above).
    let boss = |join: &str| {
        with(
            bossed_cylinder(),
            &[shell("h0000001", "f0000001", &[TOP], "1", "inside", join)],
        )
    };
    let stopped =
        "the kernel couldn't shell f0000001's solid: OCCT's offset stopped (UnknownError)";
    for features in [
        boss("intersection"),
        filleted_cube_shell("2", "intersection"),
    ] {
        let error = failure(&built(&features), "h0000001");
        assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
        assert_eq!(error.message(), stopped);
    }
    let model = built(&boss("arc"));
    assert_bspline_fillet(&model);
    assert_close(
        "the boss shelled",
        summary(&model, "h0000001").volume,
        1557.1030801184,
        1e-5,
    );
}

#[test]
fn a_solid_a_polar_pattern_turned_is_shelled_as_the_same_solid_placed_where_it_lies() {
    // FreeCAD's issue 5829 (the review's port finding, confirmed): a 20 mm cube centred on
    // z, its bottom and side edges rounded r 3 (corners where three fillets meet), and a
    // copy of it a polar pattern turns 90° about y, fused: the copy's faces keep the turn as
    // their location, and OCCT's offset refused the shell of its top (BadNormalsOnGeometry),
    // as FreeCAD 1.1.3's makeThickness of the rotated copy fused does ("command not done").
    // Silico gives OCCT the shape with its turning locations taken into its geometry, so it
    // shells it as FreeCAD shells the same copy baked (transformShape(m, True), fused,
    // makeThickness of the top, arc join, 1e-7, the CI VM 2026-12-03): 1 inward 2,940.908460
    // (area 5,956.666474) and 2 inward 5,506.695948 (5,656.395058), both valid; the
    // pattern's solid FreeCAD's 13,621.442360.
    let mut edges = Vec::new();
    for k in 1..=4 {
        edges.push(format!(
            "\"p0000001.pad.Edge(M s0000001.sketch.Edge.na00000{k})\""
        ));
        edges.push(format!(
            "\"p0000001.pad.Edge(G s0000001.sketch.Vertex.pa00000{k})\""
        ));
    }
    let turned = vec![
        rectangle("s0000001", "xy", [-10.0, -10.0], 20.0, 20.0),
        pad("p0000001", None, "s0000001", &up("20")),
        format!(
            r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "p0000001", "edges": [{}], "radius": 3}}"#,
            edges.join(", ")
        ),
        polar("t0000001", "f0000001", SOLID, "y", "90", 2),
    ];
    let model = built(&turned);
    assert_close(
        "the pattern's solid",
        summary(&model, "t0000001").volume,
        13621.442360,
        1e-9,
    );
    // FreeCAD's counts and areas for the same, 69 faces, 162 edges, 84 vertices; and the
    // copy's top (the pad's, turned to x = 20) offset to x = 20 − t, named from it: the turned
    // copy's elements numbered as they were when OCCT was given them baked.
    let copy_top = "t0000001.polar_pattern.Face(S1 p0000001.pad.Face(G s0000001.sketch.Face1))";
    for (t, freecad, area) in [
        (1.0, 2940.908460, 5956.666474),
        (2.0, 5506.695948, 5656.395058),
    ] {
        let model = built(&with(
            turned.clone(),
            &[shell(
                "h0000001",
                "t0000001",
                &[TOP],
                &format!("{t}"),
                "inside",
                "arc",
            )],
        ));
        let s = summary(&model, "h0000001");
        assert_close(&format!("{t} inward"), s.volume, freecad, 1e-9);
        assert_close(&format!("{t} inward area"), s.area, area, 1e-9);
        assert_eq!([s.faces, s.edges, s.vertices], [69, 162, 84], "{t}");
        let h = id("h0000001");
        let listed = elements(
            model.element_map(&h).unwrap(),
            model.description(&h).unwrap().clone(),
        )
        .unwrap();
        let offset = listed
            .iter()
            .find(|e| e.name.to_string() == format!("h0000001.shell.Face(G {copy_top})"))
            .unwrap_or_else(|| panic!("no offset of {copy_top}"));
        let Geometry::Face(face) = &offset.geometry else {
            panic!("{offset:?}");
        };
        let Surface::Plane { normal, location } = face.surface else {
            panic!("{face:?}");
        };
        // Along x, to the turn's round-off (a quarter turn's cosine isn't 0 in doubles).
        assert_close("the offset's normal", normal[0].abs(), 1.0, 1e-12);
        assert!(
            normal[1].abs() < 1e-12 && normal[2].abs() < 1e-12,
            "{normal:?}"
        );
        assert_close("the offset's plane", location[0], 20.0 - t, 1e-12);
        // And the copy's top itself, kept, its name its own.
        assert!(listed.iter().any(|e| e.name.to_string() == copy_top));
    }
}

/// Squares of side 20, 16, and 10 at heights 0, 10, and 20, lofted (`k0000001`), ruled or
/// smooth: every wall a B-spline patch, the ruled ones flat.
fn tapering_loft(ruled: bool) -> Vec<String> {
    let squares = [(20.0, 0.0), (16.0, 10.0), (10.0, 20.0)];
    let ids = ["s0000001", "s0000002", "s0000003"];
    super::loft_documents::lofted(
        squares
            .iter()
            .zip(ids)
            .map(|(&(side, z), id)| {
                (
                    super::loft_documents::square(id, side, [0.0, 0.0], 0.0, 0, false),
                    id,
                    z,
                )
            })
            .collect(),
        ruled,
    )
}

/// The ruled tapering loft's shell, 1 thick, its top removed, inside or outside, where its
/// offsets meet without joins between them (inside, any join; outside, the intersection
/// join), by hand. The loft is two frusta of square pyramids, a wall's plane x + 0.2z = 10
/// below z 10 and x + 0.3z = 11 above; each offset 1 along its unit normal, (1, 0, 0.2) /
/// √1.04 or (1, 0, 0.3) / √1.09, moves its plane's constant by √1.04 or √1.09. The solid the
/// offsets bound runs from z 1 (inside) or −1 (outside) to the top's plane, z 20, its half
/// width at z the lesser of the two planes', so its square's area (2w)² is a quadratic on
/// each side of where they cross, integrated exactly by Simpson's rule. The shell is the loft,
/// 10/3 · (400 + 256 + 320) + 10/3 · (256 + 100 + 160) = 4,973⅓, less the inside solid, or
/// the outside solid less the loft.
fn ruled_loft_shell_by_hand(outside: bool) -> f64 {
    let side = if outside { 1.0 } else { -1.0 };
    let (lower, upper) = (side * 1.04_f64.sqrt(), side * 1.09_f64.sqrt());
    let w = |z: f64| (10.0 + lower - 0.2 * z).min(11.0 + upper - 0.3 * z);
    let simpson = |a: f64, b: f64| {
        let area = |z: f64| 4.0 * w(z) * w(z);
        (b - a) / 6.0 * (area(a) + 4.0 * area((a + b) / 2.0) + area(b))
    };
    // Where the planes' half widths cross: 10 + lower − 0.2z = 11 + upper − 0.3z.
    let cross = 10.0 * (1.0 + upper - lower);
    let bounded = simpson(-side, cross) + simpson(cross, 20.0);
    let loft = 10.0 / 3.0 * (400.0 + 256.0 + 320.0) + 10.0 / 3.0 * (256.0 + 100.0 + 160.0);
    side * (bounded - loft)
}

#[test]
fn a_tapering_lofts_walls_shelled_either_way_with_either_join_are_built_as_freecad_builds_them() {
    // The M6 review's P15-H: next to the removed top, OCCT carries an offset wall past the
    // end of its B-spline patch to the top's plane (it extends the patch, then offsets it),
    // and the kernel's offset check measured those points against the patch as it ends, so
    // a true 1 mm wall read as 1.09 to 1.99 mm off its face, and six of these eight were
    // refused as passing the face's curvature, the ruled loft's flat walls too.
    //
    // Each is FreeCAD 1.1.3's (Part.makeLoft of the same squares, then makeThickness of the
    // top, ±1, tolerance 1e-7, joins 0 and 2, every one valid; the CI VM, 2026-12-17): its
    // faces, edges, and vertices, and its volume, measured as FreeCAD measures it (OCCT's
    // default integration), as the oracle compares them. The oracle would hold a shell of a
    // loft to a curved boolean's 1e-5; these are held to 1e-9, as every one agreed to 1e-13
    // (the same OCCT, the same steps). FreeCAD's measure of the smooth loft's offset walls
    // is up to 1.5e-5 from Silico's adaptive one (outside, with the intersection join), so
    // it's the like-for-like measure that's compared. Three of the ruled loft's are worked
    // by hand (`ruled_loft_shell_by_hand`): FreeCAD's to 1e-12, and Silico's own measure is
    // held to them at 1e-9, a planar shape's tolerance, its walls being flat.
    let mut kernel = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let inside = ruled_loft_shell_by_hand(false);
    let outside = ruled_loft_shell_by_hand(true);
    let mut wrong: Vec<String> = Vec::new();
    for (ruled, direction, join, freecad, by_hand, counts) in [
        (
            true,
            "inside",
            "arc",
            1507.5636791997,
            Some(inside),
            [19, 40, 24],
        ),
        (
            true,
            "inside",
            "intersection",
            1507.5636791997,
            Some(inside),
            [19, 40, 24],
        ),
        (true, "outside", "arc", 1811.1114676511, None, [43, 88, 48]),
        (
            true,
            "outside",
            "intersection",
            1856.7566650254,
            Some(outside),
            [19, 40, 24],
        ),
        (false, "inside", "arc", 1523.0801082726, None, [11, 24, 16]),
        (
            false,
            "inside",
            "intersection",
            1523.0824283441,
            None,
            [11, 24, 16],
        ),
        (false, "outside", "arc", 1824.4521546875, None, [23, 48, 28]),
        (
            false,
            "outside",
            "intersection",
            1867.3020973856,
            None,
            [11, 24, 16],
        ),
    ] {
        let case = format!(
            "{} {direction} {join}",
            if ruled { "ruled" } else { "smooth" }
        );
        if let Some(by_hand) = by_hand {
            assert_close(&format!("{case} by hand"), by_hand, freecad, 1e-12);
        }
        let model = built(&with(
            tapering_loft(ruled),
            &[shell(
                "h0000001",
                "k0000001",
                &["k0000001.loft.Face(G s0000003.sketch.Face1)"],
                "1",
                direction,
                join,
            )],
        ));
        // Every case's outcome, so a failure lists them all.
        let built = match model.outcome(&id("h0000001")) {
            Some(FeatureOutcome::Built { built, .. }) => built.clone(),
            other => {
                wrong.push(format!("{case}: {other:?}"));
                continue;
            }
        };
        let s = built.summary().unwrap();
        let as_freecad = kernel.measure_as_freecad(&built.shape).unwrap().volume;
        let got = [s.faces, s.edges, s.vertices];
        if relative_error(as_freecad, freecad) > 1e-9
            || by_hand.is_some_and(|v| relative_error(s.volume, v) > 1e-9)
            || got != counts
            || !s.valid
        {
            wrong.push(format!(
                "{case}: {} ({as_freecad} as FreeCAD measures) against {freecad} (by hand \
                 {by_hand:?}), {got:?} against {counts:?}, valid {}",
                s.volume, s.valid
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_b_spline_fillets_offset_nearer_than_the_thickness_is_still_refused_wherever_it_lies() {
    // The other side of P15-H's rule: only a point further than the thickness, its nearest
    // point on the end of its face's surface, goes unmeasured; one nearer is measured wherever
    // its nearest point lies. shell.md (Open questions) records the boss's concave r 1
    // fillet, a B-spline, shelled outward exactly 1, its radius, where the fillet's offset
    // degenerates to its spine: OCCT builds a sliver 0.999999 from the fillet (FreeCAD's
    // result valid, 1,829.163875), and Silico refuses it, naming two of the fillet's faces, with
    // the advice to make the wall thinner than its radius. Still refused; and 0.5 outward
    // built, FreeCAD 1.1.3's 881.887007 (makeThickness of the same cylinder, boss, and
    // fillet, join 0, tolerance 1e-7, valid; the CI VM, 2026-12-17) to a curved boolean's
    // 1e-5, as the fillet's other shells above.
    let shelled = |thickness: &str| {
        built(&with(
            bossed_cylinder(),
            &[shell(
                "h0000001",
                "f0000001",
                &[TOP],
                thickness,
                "outside",
                "arc",
            )],
        ))
    };
    let base = built(&bossed_cylinder());
    assert_bspline_fillet(&base);
    let blends: Vec<String> = names(&map(&base, "f0000001"))
        .into_iter()
        .filter(|(kind, name)| *kind == ElementKind::Face && name.starts_with("f0000001.fillet."))
        .map(|(_, name)| name)
        .collect();
    let error = failure(&shelled("1"), "h0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.parameter(), Some("thickness"), "{error:?}");
    // Two of the fillet's faces: those whose offsets OCCT made slivers.
    assert_eq!(error.elements().len(), 2, "{error:?}");
    for named in error.elements() {
        assert!(
            blends.contains(named),
            "{named} isn't the fillet's: {blends:?}"
        );
        assert!(
            error
                .message()
                .contains(&format!("{named} (its offset lies 0.999999 mm from it)")),
            "{error:?}"
        );
    }
    assert_close(
        "the boss shelled 0.5 outward",
        summary(&shelled("0.5"), "h0000001").volume,
        881.8870068038,
        1e-5,
    );
}

/// Circles r 5, 10, and 5 at heights 0, 10, and 20, lofted smooth (`k0000001`, loft_documents'
/// L5): a barrel, its wall one B-spline patch curved both ways, r 5 at each end.
fn barrel() -> Vec<String> {
    super::loft_documents::lofted(
        [(5.0, 0.0), (10.0, 10.0), (5.0, 20.0)]
            .into_iter()
            .zip(["s0000001", "s0000002", "s0000003"])
            .map(|((r, z), id)| (circles(id, "xy", &[([0.0, 0.0], r)]), id, z))
            .collect(),
        false,
    )
}

#[test]
fn a_barrels_wall_shelled_inside_is_built_within_its_end_radius_and_refused_past_it() {
    // P15-H's rule on a wall curved both ways. Its top removed and shelled 4 inside, the
    // wall's offset is carried up past its patch's end to the top's plane, as the tapering
    // loft's is, and was refused (4.379967 from it); it is built, FreeCAD 1.1.3's (makeLoft
    // of the same circles, smooth, then makeThickness of the top, −4, tolerance 1e-7, joins
    // 0 and 2, valid; the CI VM, 2026-12-17), measured as FreeCAD measures it, to 1e-9, as
    // the tapering loft's. 5.5 inside passes the wall's end radius, 5, so its offset passes
    // the axis near the top, as a frustum's past its apex: FreeCAD's result with the arc join
    // is invalid (4,068.795543), and Silico refuses it naming the wall, whose offset lies
    // nearer than 5.5, its nearest point on the patch's end there: measured, whereas one
    // further isn't. With the intersection join OCCT gives the barrel back unchanged
    // (FreeCAD's result the loft's 4,502.949485, its 3 faces), which Silico refuses as
    // offsetting no face.
    let mut kernel = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let top = "k0000001.loft.Face(G s0000003.sketch.Face1)";
    let wall =
        "k0000001.loft.Face(G s0000001.sketch.Edge.ca000001, G s0000003.sketch.Edge.ca000001)";
    for join in ["arc", "intersection"] {
        let model = built(&with(
            barrel(),
            &[shell("h0000001", "k0000001", &[top], "4", "inside", join)],
        ));
        let built = match model.outcome(&id("h0000001")) {
            Some(FeatureOutcome::Built { built, .. }) => built.clone(),
            other => panic!("4 {join}: {other:?}"),
        };
        let s = built.summary().unwrap();
        assert_close(
            &format!("4 {join}"),
            kernel.measure_as_freecad(&built.shape).unwrap().volume,
            3471.965893684,
            1e-9,
        );
        assert_eq!([s.faces, s.edges, s.vertices], [5, 6, 4], "4 {join}");
        assert!(s.valid, "4 {join}");
    }
    let model = built(&with(
        barrel(),
        &[shell(
            "h0000001",
            "k0000001",
            &[top],
            "5.5",
            "inside",
            "arc",
        )],
    ));
    let error = failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.parameter(), Some("thickness"), "{error:?}");
    assert_eq!(error.elements(), [wall.to_string()], "{error:?}");
    let lies = error
        .message()
        .split(&format!("{wall} (its offset lies "))
        .nth(1)
        .and_then(|rest| rest.split(" mm").next())
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or_else(|| panic!("no distance: {error:?}"));
    assert!(lies < 5.5 - 1e-7, "{error:?}");
    let error = failure(
        &built(&with(
            barrel(),
            &[shell(
                "h0000001",
                "k0000001",
                &[top],
                "5.5",
                "inside",
                "intersection",
            )],
        )),
        "h0000001",
    );
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert!(
        error
            .message()
            .contains("the shell offsets no face of k0000001's solid"),
        "{error:?}"
    );
}

#[test]
fn a_square_swept_round_an_arc_and_shelled_outside_with_the_intersection_join_is_built() {
    // The sweep's side of P15-H. A 2 × 2 square swept up 20, round a quarter arc r 10, and
    // on 30 (path_sweep_documents' tube path): its walls along the arc are cylinders trimmed
    // to it, and outward with the intersection join each wall's offset is carried past its
    // trim to meet its neighbours' outside. Measured against the trim, those points had no
    // nearest point on it (OCCT's projection onto an analytic surface keeps only the feet
    // inside its bounds), so the shell was refused as unmeasurable; measured against the
    // cylinder the trim is of, as OCCT extends it, it is built. Either end removed, t thick:
    // the square grown to 2 + 2t swept along the path, 50 + 5π long (its centre's, by
    // Pappus, the square being symmetric about it), and the kept end's offset slab, (2 +
    // 2t)² · t, less the sweep's 4 · (50 + 5π): 254.5 + 25π at 0.5, and 10.44 · (50 + 5π) +
    // 12.996 at 0.9. FreeCAD 1.1.3's makePipeShell of the same square along the same path
    // and makeThickness of either end, join 2, tolerance 1e-7, is that (333.039816,
    // 698.987137; valid, 27 faces, 56 edges, 32 vertices; the CI VM, 2026-12-17).
    let base = vec![
        super::sweeps::polygon(
            "s0000001",
            "xy",
            &[[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
        ),
        super::path_sweeps::tube_path(20.0, 10.0, 30.0),
        super::path_sweeps::path_sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
    ];
    let length = 50.0 + 5.0 * PI;
    for end in [
        "e0000001.sweep.Face(M s0000001.sketch.Face1)",
        "e0000001.sweep.Face(G s0000001.sketch.Face1)",
    ] {
        for (t, by_hand) in [("0.5", 254.5 + 25.0 * PI), ("0.9", 10.44 * length + 12.996)] {
            let model = built(&with(
                base.clone(),
                &[shell(
                    "h0000001",
                    "e0000001",
                    &[end],
                    t,
                    "outside",
                    "intersection",
                )],
            ));
            let s = summary(&model, "h0000001");
            assert_close(&format!("{end} {t}"), s.volume, by_hand, 1e-9);
            assert_eq!([s.faces, s.edges, s.vertices], [27, 56, 32], "{end} {t}");
            assert!(s.valid, "{end} {t}");
        }
    }
}

/// A polygon's area and the x of its centroid, its corners counter-clockwise.
fn area_and_centroid_x(corners: &[[f64; 2]]) -> (f64, f64) {
    let n = corners.len();
    let (mut twice, mut moment) = (0.0, 0.0);
    for i in 0..n {
        let ([x0, y0], [x1, y1]) = (corners[i], corners[(i + 1) % n]);
        let cross = x0 * y1 - x1 * y0;
        twice += cross;
        moment += (x0 + x1) * cross;
    }
    (twice / 2.0, moment / (3.0 * twice))
}

/// A convex polygon, its corners counter-clockwise, with each side moved `t` outward (inward
/// where `t` is negative) and its corners where the moved sides meet: the section of a wall
/// offset with the intersection join.
fn offset_polygon(corners: &[[f64; 2]], t: f64) -> Vec<[f64; 2]> {
    let n = corners.len();
    let sides: Vec<([f64; 2], [f64; 2])> = (0..n)
        .map(|i| {
            let ([ax, ay], [bx, by]) = (corners[i], corners[(i + 1) % n]);
            let (dx, dy) = (bx - ax, by - ay);
            let length = (dx * dx + dy * dy).sqrt();
            ([ax + t * dy / length, ay - t * dx / length], [dx, dy])
        })
        .collect();
    (0..n)
        .map(|i| {
            let ([px, py], [dx, dy]) = sides[(i + n - 1) % n];
            let ([qx, qy], [ex, ey]) = sides[i];
            let s = ((qx - px) * ey - (qy - py) * ex) / (dx * ey - dy * ex);
            [px + s * dx, py + s * dy]
        })
        .collect()
}

#[test]
fn a_slanted_wall_swept_round_an_arc_is_shelled_against_its_cones_own_nappe() {
    // The M6 review's P15-H, round 1: a profile's slanted side swept round the tube path's
    // arc is a cone trimmed to it, and measured against the whole cone, both nappes, its
    // offset toward the apex lay nearer the other nappe than the thickness (0.20162 from it,
    // the slant's 87° cone, 0.5 outward): refused, where FreeCAD builds it. Measured against
    // the face's own nappe, which OCCT never extends past its apex, it's built. A trapezoid,
    // its slants two cones, and a quadrilateral, its bottom one, swept up 20, round a
    // quarter arc r 10 about an axis at x = −10, and on 30, either end removed. With the
    // intersection join each section is the profile's offset polygon, so by Pappus (the
    // arc's radius at a section's centroid 10 + x̄) a section of area a sweeps
    // a · (50 + (10 + x̄) · π/2): outward 0.5 the grown section's sweep and its slab at the
    // kept end less the profile's, inward the profile's less the shrunk section's, its
    // cavity 0.5 short of the kept end (inward the arc join is the same solid). Outward with
    // the arc join, FreeCAD 1.1.3's (makePipeShell of the same profile along the same path,
    // then makeThickness of either end, tolerance 1e-7, joins 0 and 2, every one valid; the
    // CI VM, 2026-12-17; the intersection join's and the inward ones are the values by hand
    // to 1e-12), measured as FreeCAD measures it, to a curved shape's 1e-8 (the oracle's
    // CURVED).
    let profiles: [(&[[f64; 2]], f64); 2] = [
        (
            &[[-2.0, -1.0], [2.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
            400.9762744659,
        ),
        (
            &[[-8.0, 0.0], [2.0, 0.5], [2.0, 3.0], [-8.0, 3.0]],
            842.9399455965,
        ),
    ];
    let swept = |corners: &[[f64; 2]], extra: f64| {
        let (a, x) = area_and_centroid_x(corners);
        a * (50.0 + (10.0 + x) * PI / 2.0 + extra)
    };
    let mut kernel = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let mut wrong = Vec::new();
    for (corners, outward_arc) in profiles {
        let base = vec![
            super::sweeps::polygon("s0000001", "xy", corners),
            super::path_sweeps::tube_path(20.0, 10.0, 30.0),
            super::path_sweeps::path_sweep(
                "e0000001", "sweep", None, "s0000001", "s0000002", "follow",
            ),
        ];
        let outward = swept(&offset_polygon(corners, 0.5), 0.5) - swept(corners, 0.0);
        let inward = swept(corners, 0.0) - swept(&offset_polygon(corners, -0.5), -0.5);
        for end in [
            "e0000001.sweep.Face(M s0000001.sketch.Face1)",
            "e0000001.sweep.Face(G s0000001.sketch.Face1)",
        ] {
            for (direction, join, expected, counts) in [
                ("outside", "arc", outward_arc, [47, 96, 52]),
                ("outside", "intersection", outward, [27, 56, 32]),
                ("inside", "arc", inward, [27, 56, 32]),
                ("inside", "intersection", inward, [27, 56, 32]),
            ] {
                let case = format!("{corners:?} {end} {direction} {join}");
                let model = built(&with(
                    base.clone(),
                    &[shell(
                        "h0000001",
                        "e0000001",
                        &[end],
                        "0.5",
                        direction,
                        join,
                    )],
                ));
                let built = match model.outcome(&id("h0000001")) {
                    Some(FeatureOutcome::Built { built, .. }) => built.clone(),
                    other => {
                        wrong.push(format!("{case}: {other:?}"));
                        continue;
                    }
                };
                let s = built.summary().unwrap();
                let as_freecad = kernel.measure_as_freecad(&built.shape).unwrap().volume;
                if relative_error(as_freecad, expected) > 1e-8 {
                    wrong.push(format!(
                        "{case}: {as_freecad} as FreeCAD measures, not {expected}"
                    ));
                }
                if join == "intersection" && relative_error(s.volume, expected) > 1e-9 {
                    wrong.push(format!("{case}: {} by Silico, not {expected}", s.volume));
                }
                if [s.faces, s.edges, s.vertices] != counts || !s.valid {
                    wrong.push(format!(
                        "{case}: {:?} valid {}",
                        [s.faces, s.edges, s.vertices],
                        s.valid
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_slanted_wall_revolved_is_shelled_against_its_cones_own_nappe() {
    // P15-H's cone on a revolve, refused before the review too: (2, 0), (12, 0.5), (12, 3),
    // and (2, 3) on xy revolved 90° about y, its bottom side a cone of semi-angle about 87°
    // whose apex lies on the axis just below it, untrimmed in the revolve's face. 0.5
    // outward, its offset passes nearer the cone's other nappe than 0.5 (0.20162), and was
    // refused; measured against the face's own nappe, it's built, as FreeCAD 1.1.3 builds it
    // (the same face revolved, then makeThickness of either end, tolerance 1e-7, joins 0
    // and 2, every one valid; the CI VM, 2026-12-17), each measured as FreeCAD measures it,
    // to a curved shape's 1e-8 (the oracle's CURVED). Inward too.
    let base = vec![
        super::sweeps::polygon(
            "s0000001",
            "xy",
            &[[2.0, 0.0], [12.0, 0.5], [12.0, 3.0], [2.0, 3.0]],
        ),
        super::sweeps::turned(
            "r0000001",
            "revolve",
            None,
            "s0000001",
            "y_axis",
            &super::sweeps::angle("90"),
        ),
    ];
    let mut kernel = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let mut wrong = Vec::new();
    for (end, values) in [
        (
            "r0000001.revolve.Face(M s0000001.sketch.Face1)",
            [
                165.8577324878,
                169.7756038319,
                135.3705060981,
                135.3705061640,
            ],
        ),
        (
            "r0000001.revolve.Face(G s0000001.sketch.Face1)",
            [
                165.8577324878,
                169.7756102231,
                135.3705060835,
                135.3705060901,
            ],
        ),
    ] {
        for ((direction, join, counts), expected) in [
            ("outside", "arc", [23, 48, 28]),
            ("outside", "intersection", [11, 24, 16]),
            ("inside", "arc", [11, 24, 16]),
            ("inside", "intersection", [11, 24, 16]),
        ]
        .into_iter()
        .zip(values)
        {
            let case = format!("{end} {direction} {join}");
            let model = built(&with(
                base.clone(),
                &[shell(
                    "h0000001",
                    "r0000001",
                    &[end],
                    "0.5",
                    direction,
                    join,
                )],
            ));
            let built = match model.outcome(&id("h0000001")) {
                Some(FeatureOutcome::Built { built, .. }) => built.clone(),
                other => {
                    wrong.push(format!("{case}: {other:?}"));
                    continue;
                }
            };
            let s = built.summary().unwrap();
            let as_freecad = kernel.measure_as_freecad(&built.shape).unwrap().volume;
            if relative_error(as_freecad, expected) > 1e-8 {
                wrong.push(format!(
                    "{case}: {as_freecad} as FreeCAD measures, not {expected}"
                ));
            }
            if [s.faces, s.edges, s.vertices] != counts || !s.valid {
                wrong.push(format!(
                    "{case}: {:?} valid {}",
                    [s.faces, s.edges, s.vertices],
                    s.valid
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A triangle (0, 0), (5, 0), (0, 10) on xy revolved a whole turn about y, a cone r 5 and
/// 10 tall to a point on the axis, and the name of its base, its one planar face.
fn revolved_cone() -> (Vec<String>, String) {
    revolved_with_bottom(&[[0.0, 0.0], [5.0, 0.0], [0.0, 10.0]])
}

#[test]
fn a_pointed_cone_revolved_whole_is_shelled_through_its_apex_as_freecad_shells_it() {
    // #731 through a document: a triangle (0, 0), (5, 0), (0, 10) on xy revolved a whole
    // turn about y, a cone r 5 and 10 tall to a point on the axis, its base removed. The
    // offset's apex lies on the axis, where OCCT's projection finds no foot, and was refused
    // as unmeasured; the bridge works it in closed form. FreeCAD 1.1.3 (the same triangle
    // revolved, then makeThickness of the base, tolerance 1e-7, joins 0 and 2; talos,
    // 2026-12-18) builds each valid, its volume by hand: 1 inward either join,
    // 250π/3 − π(10 − √5)³/12; 1 outward, π(10 + √5)³/12 − 250π/3 with the intersection
    // join and 217.101752 with the arc's ball on the apex (adversarial_thick_solid.rs).
    let (base, plane) = revolved_cone();
    let cubed = |x: f64| x * x * x;
    let inward = 250.0 * PI / 3.0 - PI * cubed(10.0 - 5f64.sqrt()) / 12.0;
    let outward = PI * cubed(10.0 + 5f64.sqrt()) / 12.0 - 250.0 * PI / 3.0;
    let mut kernel = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let mut wrong = Vec::new();
    for (direction, join, expected, counts) in [
        ("inside", "arc", inward, [3, 6, 4]),
        ("inside", "intersection", inward, [3, 6, 4]),
        ("outside", "arc", 217.101751794, [4, 8, 5]),
        ("outside", "intersection", outward, [3, 6, 4]),
    ] {
        let case = format!("{direction} {join}");
        let model = built(&with(
            base.clone(),
            &[shell(
                "h0000001",
                "r0000001",
                &[&plane],
                "1",
                direction,
                join,
            )],
        ));
        let built = match model.outcome(&id("h0000001")) {
            Some(FeatureOutcome::Built { built, .. }) => built.clone(),
            other => {
                wrong.push(format!("{case}: {other:?}"));
                continue;
            }
        };
        let s = built.summary().unwrap();
        let as_freecad = kernel.measure_as_freecad(&built.shape).unwrap().volume;
        if relative_error(as_freecad, expected) > 1e-8 {
            wrong.push(format!(
                "{case}: {as_freecad} as FreeCAD measures, not {expected}"
            ));
        }
        if [s.faces, s.edges, s.vertices] != counts || !s.valid {
            wrong.push(format!(
                "{case}: {:?} valid {}",
                [s.faces, s.edges, s.vertices],
                s.valid
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_pointed_cone_shelled_inward_past_where_its_cavity_vanishes_is_an_invalid_result() {
    // #731: the cone above 5 inward with the arc join, past 2√5, where by hand nothing is
    // hollowed. OCCT builds it valid at 262.143801, more than the cone's 250π/3 = 261.799388,
    // and FreeCAD 1.1.3 keeps it (talos, 2026-12-18); an inward wall holding no less than its
    // base is refused, in the shell's words for a result that isn't a solid.
    let (base, plane) = revolved_cone();
    let model = built(&with(
        base,
        &[shell(
            "h0000001",
            "r0000001",
            &[&plane],
            "5",
            "inside",
            "arc",
        )],
    ));
    let error = failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::InvalidResult, "{error:?}");
    assert_eq!(
        error.message(),
        "the kernel's shell of r0000001's solid isn't a valid solid"
    );
    assert!(error.elements().is_empty());
    assert_eq!(
        error.suggestion(),
        Some(
            "try another thickness or join: a wall as thick as half the solid's width, or thinner than the kernel's precision, isn't a solid"
        )
    );
}

/// A profile on xy revolved a whole turn about y, and the name of its one planar face at
/// y = 0, its bottom.
fn revolved_with_bottom(points: &[[f64; 2]]) -> (Vec<String>, String) {
    let base = vec![
        super::sweeps::polygon("s0000001", "xy", points),
        super::sweeps::turned(
            "r0000001",
            "revolve",
            None,
            "s0000001",
            "y_axis",
            &super::sweeps::angle("360"),
        ),
    ];
    let revolved = built(&base);
    let r = id("r0000001");
    let listed = elements(
        revolved.element_map(&r).unwrap(),
        revolved.description(&r).unwrap().clone(),
    )
    .unwrap();
    let bottoms: Vec<String> = listed
        .iter()
        .filter(|e| match &e.geometry {
            Geometry::Face(face) => matches!(
                face.surface,
                Surface::Plane { normal, location } if normal[1].abs() > 1.0 - 1e-9 && location[1].abs() < 1e-9
            ),
            _ => false,
        })
        .map(|e| e.name.to_string())
        .collect();
    assert_eq!(bottoms.len(), 1, "{bottoms:?}");
    (base, bottoms[0].clone())
}

/// A cup r 40, 30 tall, its floor 1 thick across r 20, its wall 20 thick: the profile
/// (0, 0), (40, 0), (40, 30), (20, 30), (20, 1), (0, 1) revolved about y.
const CUP: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [40.0, 0.0],
    [40.0, 30.0],
    [20.0, 30.0],
    [20.0, 1.0],
    [0.0, 1.0],
];

#[test]
fn a_wall_thicker_than_a_floor_on_its_removed_face_is_refused_as_reaching_outside() {
    // #735: the cup's bottom removed and shelled inward thicker than its floor. OCCT carries
    // the floor's offset down past the open bottom, t − 1 below it, and calls the solid valid:
    // at 4 with the arc join 18,704π + 160π² + 128π/3 = 60,473.53, where by hand nothing of
    // the floor is hollowed and the shell is 55,537.02 (17,680π = 55,543.36 with the
    // intersection join, its wall's offset at r 24 down to the bottom; the arc join's, a
    // circle r 4 about the floor's edge at r 20, y 1, takes 6.33 more below y = 1), FreeCAD
    // 1.1.3's makeThickness building OCCT's (docs/ports/shell.md, section 7). Refused at 4, 4.6, 5,
    // and 6, either join, reaching 3, 3.6, 4, and 5 outside; and at 1.0005, its floor's offset
    // 5e-4 past the bottom (the arc join's 5.001e-4, OCCT's box of it 1e-7 further, as at 4,
    // 3.0000001), further than OCCT can tell (1e-7 and the result's tolerance, 1e-6 with the
    // arc join, 2e-7 with the intersection join).
    let (base, bottom) = revolved_with_bottom(&CUP);
    let mut wrong = Vec::new();
    for (t, arc, intersection) in [
        ("4", "3", "3"),
        ("4.6", "3.6", "3.6"),
        ("5", "4", "4"),
        ("6", "5", "5"),
        ("1.0005", "5.001e-4", "5e-4"),
    ] {
        for (join, reach) in [("arc", arc), ("intersection", intersection)] {
            let model = built(&with(
                base.clone(),
                &[shell("h0000001", "r0000001", &[&bottom], t, "inside", join)],
            ));
            let error = match model.outcome(&id("h0000001")) {
                Some(FeatureOutcome::Built { .. }) => {
                    wrong.push(format!("{t} {join}: built"));
                    continue;
                }
                _ => failure(&model, "h0000001"),
            };
            let message = format!(
                "the shell of r0000001's solid reaches {reach} mm outside it: the wall is thicker than a floor or flange on a removed face"
            );
            if error.code() != ErrorCode::InvalidResult
                || error.message() != message
                || error.parameter() != Some("thickness")
                || error.suggestion()
                    != Some(
                        "make the wall thinner than the thinnest floor or flange the removed face bounds",
                    )
            {
                wrong.push(format!("{t} {join}: {error:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_wall_thinner_than_the_floor_is_built_inside_its_base() {
    // The cup above 0.5 inward: the floor's offset 0.5 above the open bottom, inside it. By
    // hand, the base 36,400π less the cavity. With the intersection join the floor's and the
    // wall's offsets meet at r 20.5, y 0.5, so the cavity is r < 20.5 below y = 0.5 and
    // 20.5 ≤ r ≤ 39.5 below 29.5: 210.125π + 33,630π, the shell 2,559.875π = 8,042.084494.
    // With the arc join the concave edge at r 20, y 1 keeps only a quarter disc r 0.5 of the
    // square [20, 20.5] × [0.5, 1] the intersection keeps: less the square revolved, 10.125π,
    // plus the quarter disc revolved, (π²/8)(20 + 2/(3π)) = 2.5π² + π/12: 2,549.75π + 2.5π²
    // + π/12 = 8,035.211679.
    let (base, bottom) = revolved_with_bottom(&CUP);
    let mut kernel = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let mut wrong = Vec::new();
    for (join, expected, counts) in [
        (
            "arc",
            2_549.75 * PI + 2.5 * PI * PI + PI / 12.0,
            [10, 14, 9],
        ),
        ("intersection", 2_559.875 * PI, [9, 12, 8]),
    ] {
        let model = built(&with(
            base.clone(),
            &[shell(
                "h0000001",
                "r0000001",
                &[&bottom],
                "0.5",
                "inside",
                join,
            )],
        ));
        let built = match model.outcome(&id("h0000001")) {
            Some(FeatureOutcome::Built { built, .. }) => built.clone(),
            other => {
                wrong.push(format!("{join}: {other:?}"));
                continue;
            }
        };
        let measured = kernel.measure_as_freecad(&built.shape).unwrap();
        if relative_error(measured.volume, expected) > 1e-8 {
            wrong.push(format!("{join}: {}, not {expected}", measured.volume));
        }
        // FreeCAD 1.1.3's counts (talos, 2026-12-18), and its box inside the cup's, its
        // least y the open bottom's 0.
        let s = built.summary().unwrap();
        if [s.faces, s.edges, s.vertices] != counts || !s.valid {
            wrong.push(format!(
                "{join}: {:?}, valid {}",
                [s.faces, s.edges, s.vertices],
                s.valid
            ));
        }
        match measured.bounds {
            Some([low, high])
                if low[1].abs() < 1e-6
                    && (high[1] - 30.0).abs() < 1e-6
                    && low[0] >= -40.0 - 1e-6
                    && high[0] <= 40.0 + 1e-6
                    && low[2] >= -40.0 - 1e-6
                    && high[2] <= 40.0 + 1e-6 => {}
            other => wrong.push(format!("{join}: its box {other:?}")),
        }
    }
    assert!((2_549.75 * PI + 2.5 * PI * PI + PI / 12.0 - 8_035.211679).abs() < 1e-6);
    assert!((2_559.875 * PI - 8_042.084494).abs() < 1e-6);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_cone_on_a_floor_thinner_than_the_wall_is_refused_as_the_cup_is() {
    // #735: a cone standing on the cup's floor, r 5 at y = 1 to its point at y = 11, in a
    // cup whose wall is 20 thick: 4 inward, its offset apex measured in closed form (#731),
    // the floor's offset 3 below the open bottom, refused as the plain cup is. A cone on a
    // 0.5 flange (r 15) is built: OCCT cuts its flange through inside the base's box, as it
    // does a post's, which the box doesn't see (OCCT's wrong result, FreeCAD's too:
    // docs/ports/shell.md, section 7).
    let (base, bottom) = revolved_with_bottom(&[
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 30.0],
        [20.0, 30.0],
        [20.0, 1.0],
        [5.0, 1.0],
        [0.0, 11.0],
    ]);
    for join in ["arc", "intersection"] {
        let model = built(&with(
            base.clone(),
            &[shell(
                "h0000001",
                "r0000001",
                &[&bottom],
                "4",
                "inside",
                join,
            )],
        ));
        let error = failure(&model, "h0000001");
        assert_eq!(error.code(), ErrorCode::InvalidResult, "{join}: {error:?}");
        assert_eq!(
            error.message(),
            "the shell of r0000001's solid reaches 3 mm outside it: the wall is thicker than a floor or flange on a removed face",
            "{join}"
        );
    }
}

#[test]
fn a_flange_cut_through_inside_its_bases_box_is_built_as_freecad_builds_it() {
    // #735, what the box doesn't see: a post r 4.75, 10 tall, on a flange r 15, 0.5 thick, its
    // bottom removed and shelled 4 inward with the arc join. OCCT cuts the flange through
    // inside the base's box and calls the solid valid, 634.798066, as FreeCAD 1.1.3's
    // makeThickness builds it (talos, 2026-12-18: valid, 6 faces, 8 edges, 6 vertices, its
    // least y 0), where by hand the post's cavity is under π · 0.75² · 6 ≈ 11 of its
    // 1,026.809924. OCCT's wrong result, accepted (docs/ports/shell.md, section 7).
    let (base, bottom) = revolved_with_bottom(&[
        [0.0, 0.0],
        [15.0, 0.0],
        [15.0, 0.5],
        [4.75, 0.5],
        [4.75, 10.0],
        [0.0, 10.0],
    ]);
    let model = built(&with(
        base,
        &[shell(
            "h0000001",
            "r0000001",
            &[&bottom],
            "4",
            "inside",
            "arc",
        )],
    ));
    let built = match model.outcome(&id("h0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => built.clone(),
        other => panic!("{other:?}"),
    };
    let mut kernel = KernelWorker::start_worker(Path::new(WORKER)).unwrap();
    let volume = kernel.measure_as_freecad(&built.shape).unwrap().volume;
    assert!(relative_error(volume, 634.798066) < 1e-8, "{volume}");
    let s = built.summary().unwrap();
    assert_eq!([s.faces, s.edges, s.vertices], [6, 8, 6]);
    assert!(s.valid);
}
