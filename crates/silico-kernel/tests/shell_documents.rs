//! M6.10 on the real kernel: shells rebuilt through the document (docs/ports/shell.md, §7,
//! and docs/roadmap/m6-features.md, M6.10). The cube's 3,392, and its side and join each
//! changing the result; a pad's top face, removed by name, found again after the pad's
//! length changes, and `reference_broken` with candidates once an edit splits it; a fillet
//! on an inside edge, named from the offset faces it joins, surviving a change of thickness;
//! each refusal of the rebuild OCCT comes to, with its code, parameter, and elements; and a
//! fillet between curved faces (a B-spline face) shelled with the intersection join, which
//! the kernel's offset check must not refuse (shell.md's open question). Every volume and
//! area is worked by hand. Sketches are solved as stored, by the fake sketch solver.

use super::close::assert_close;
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
use silico_core::kernel::{ElementKind, Surface};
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
