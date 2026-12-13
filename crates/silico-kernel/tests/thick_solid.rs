//! The kernel's thick solid (docs/ports/shell.md, §7, *The kernel*; M6.9): a solid hollowed by
//! removing faces and offsetting the rest, on the real kernel. Every volume, area, and count
//! is worked out by hand from the solid and the thickness; FreeCAD's three Part tests (§5)
//! are among them. The history is checked entry by entry against where each element must be.
//! Every refusal of §2 comes back as data, and none is a crash; and the same request gives
//! the same bytes on any worker and through the pool.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::time::Duration;

use super::close::assert_close;
use super::cube_elements::cube;
use super::face_where::face_where;
use super::kernel::kernel;
use silico_core::ErrorCode;
use silico_core::kernel::{
    BuiltData, ElementFate, Generation, KernelRequest, Primitive, ShapeData, Surface, ThickJoin,
};
use silico_core::pool::{KernelPool, Outcome};
use silico_kernel::{Built, KernelErrorKind, Shape, describe_whole, make, summarize, thick_solid};
use silico_protocol::{
    BooleanOp, Description, EdgeCurve, ElementKind, ElementRef, FaceOffset, LooseElements,
    OffsetStatus, Operation, Refusal,
};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// The relative precision a summary's volume and area are integrated to.
const PRECISE: f64 = 1e-9;

/// How far a point worked out by hand may be from where OCCT puts it, in millimetres.
const NEAR: f64 = 1e-9;

/// OCCT's box's top face (z = side): Face6 (common/cube_elements.rs).
const TOP: u32 = 6;

fn cylinder(radius: f64, height: f64) -> Shape {
    make(&Primitive::Cylinder { radius, height }).unwrap()
}

/// A box of `dx` × `dy` × `dz` at the origin.
fn block(dx: f64, dy: f64, dz: f64) -> Shape {
    make(&Primitive::Box { dx, dy, dz }).unwrap()
}

fn shelled(shape: &Shape, faces: &[u32], thickness: f64, join: ThickJoin) -> Built {
    thick_solid(shape, faces, thickness, join).unwrap()
}

fn refusal(shape: &Shape, faces: &[u32], thickness: f64, join: ThickJoin) -> Refusal {
    match thick_solid(shape, faces, thickness, join) {
        Ok(_) => panic!("{faces:?} at {thickness} was built"),
        Err(e) => e.refusal().clone(),
    }
}

fn assert_near(what: &str, got: [f64; 3], want: [f64; 3]) {
    let off = (0..3).map(|i| (got[i] - want[i]).abs()).fold(0.0, f64::max);
    assert!(off <= NEAR, "{what}: got {got:?}, want {want:?}");
}

/// The volume, area, and face, edge, and vertex counts of a valid result.
fn assert_shell(what: &str, built: &Built, volume: f64, area: f64, counts: [u32; 3]) {
    let s = summarize(&built.shape).unwrap();
    assert!(s.valid, "{what}: the result isn't valid");
    assert_close(&format!("{what}: volume"), s.volume, volume, PRECISE);
    assert_close(&format!("{what}: area"), s.area, area, PRECISE);
    assert_eq!([s.faces, s.edges, s.vertices], counts, "{what}: the counts");
    assert_eq!(built.history.result.solids, 1, "{what}: one solid");
}

#[test]
fn a_20_cube_with_its_top_removed_and_2_inward_is_3392_by_hand() {
    // M6.9's hand value: the cube less a cavity 16 × 16 across and 18 deep, 8,000 − 4,608;
    // its area the five outer faces (2,000), the four inner sides (16 × 18 each), the floor
    // (16 × 16), and the rim (20² − 16²). Every edge of the cube is convex and the offset
    // goes in, so the offset faces meet and the join changes nothing.
    for join in [ThickJoin::Arc, ThickJoin::Intersection] {
        let built = shelled(&cube(20.0), &[TOP], -2.0, join);
        assert_shell(
            &format!("{join:?}"),
            &built,
            8000.0 - 16.0 * 16.0 * 18.0,
            2000.0 + 4.0 * 16.0 * 18.0 + 16.0 * 16.0 + (400.0 - 256.0),
            [11, 24, 16],
        );
    }
}

#[test]
fn a_20_cube_with_its_top_removed_and_2_outward_is_by_hand_for_either_join() {
    // The intersection join: a 24 × 24 × 22 block (the top stays at z = 20) less the cube,
    // M6.9's 4,672; its area the four outer sides (24 × 22), the bottom (24²), the cube's
    // five faces inside, and the rim (24² − 20²).
    let sharp = shelled(&cube(20.0), &[TOP], 2.0, ThickJoin::Intersection);
    assert_shell(
        "intersection",
        &sharp,
        24.0 * 24.0 * 22.0 - 8000.0,
        4.0 * 24.0 * 22.0 + 576.0 + 2000.0 + (576.0 - 400.0),
        [11, 24, 16],
    );
    // The arc join: everything within 2 of the cube below its top. Five slabs 20 × 20 × 2,
    // a quarter tube r 2 on each of the eight edges below the top (20π each), and an eighth
    // of a ball r 2 at each bottom corner. Its area: the five faces inside and their five
    // offsets (400 each), the tubes' (20π each), the balls' (2π each), and the rim, a 24
    // square with corners rounded r 2, less the 20 square: 160 + 4π. Its faces: those ten,
    // the eight tubes, the four balls, and the rim.
    let round = shelled(&cube(20.0), &[TOP], 2.0, ThickJoin::Arc);
    assert_shell(
        "arc",
        &round,
        4000.0 + 160.0 * PI + 16.0 * PI / 3.0,
        4000.0 + 160.0 * PI + 8.0 * PI + 160.0 + 4.0 * PI,
        [23, 48, 28],
    );
}

#[test]
fn shells_of_other_solids_are_by_hand() {
    // Top and bottom removed, 2 inward: a tube 20 tall, a 16 square hole through it.
    let tube = shelled(&cube(20.0), &[5, TOP], -2.0, ThickJoin::Arc);
    assert_shell(
        "the tube",
        &tube,
        8000.0 - 16.0 * 16.0 * 20.0,
        4.0 * 400.0 + 4.0 * 16.0 * 20.0 + 2.0 * (400.0 - 256.0),
        [10, 24, 16],
    );
    // A cylinder r 5, 10 tall, its top (OCCT's Face2) removed, 4 inward: less a cylinder r 1,
    // 6 deep. Area: the side (100π), the bottom (25π), the inside's side (2π · 1 · 6) and
    // floor (π), and the ring (25π − π).
    let cup = shelled(&cylinder(5.0, 10.0), &[2], -4.0, ThickJoin::Arc);
    assert_shell(
        "the cup",
        &cup,
        250.0 * PI - 6.0 * PI,
        100.0 * PI + 25.0 * PI + 12.0 * PI + PI + 24.0 * PI,
        [5, 6, 4],
    );
    // A wall 9.9 thick in a 20 cube: a cavity 0.2 across and 10.1 deep.
    let thick = shelled(&cube(20.0), &[TOP], -9.9, ThickJoin::Arc);
    let s = summarize(&thick.shape).unwrap();
    assert!(s.valid);
    assert_close(
        "9.9 thick: volume",
        s.volume,
        8000.0 - 0.2 * 0.2 * 10.1,
        PRECISE,
    );
}

#[test]
fn freecads_thickness_tests_are_by_hand() {
    // PartDesign's TestThickness.testReversedThickness: a 10 cube, Face1 removed, 1 inward:
    // 11 faces, and 51 names, so 24 edges and 16 vertices. The cavity is 9 × 8 × 8.
    let reversed = shelled(&cube(10.0), &[1], -1.0, ThickJoin::Arc);
    let s = summarize(&reversed.shape).unwrap();
    assert!(s.valid);
    assert_close(
        "TestThickness: volume",
        s.volume,
        1000.0 - 9.0 * 8.0 * 8.0,
        PRECISE,
    );
    assert_eq!([s.faces, s.edges, s.vertices], [11, 24, 16]);
    assert_eq!(s.faces + s.edges + s.vertices, 51);

    // Part's PartFeaturesTest.testThickness: a 1 × 2 × 3 box, Face1 removed, 0.25 outward,
    // the intersection join: 4.9375 (1.25 · 2.5 · 3.5 − 6), area 42.5 (the outside's
    // 8.75 + 8.75 + 6.25, the inside's 6 + 6 + 4, the cap's 2.75), its box (0, −0.25,
    // −0.25) to (1.25, 2.25, 3.25).
    let outward = shelled(&block(1.0, 2.0, 3.0), &[1], 0.25, ThickJoin::Intersection);
    assert_shell("PartFeatures", &outward, 4.9375, 42.5, [11, 24, 16]);
    let [low, high] = summarize(&outward.shape).unwrap().bounds.unwrap();
    assert_near("PartFeatures: low", low, [0.0, -0.25, -0.25]);
    assert_near("PartFeatures: high", high, [1.25, 2.25, 3.25]);

    // Part's TopoShapeExpansionTest.makeElementThickSolid: a unit cube, its x = 0 and x = 1
    // faces removed, 0.1 outward with the arc: the four faces inside (4) and their offsets
    // (4), four quarter tubes r 0.1 and 1 long (0.2π), and two caps, each a 1.2 square with
    // corners rounded r 0.1 less the unit square (0.4 + 0.01π): 8.8 + 0.22π, which FreeCAD
    // pins at 9.4911509. Its volume is the caps' section times 1.
    let open = shelled(&cube(1.0), &[1, 2], 0.1, ThickJoin::Arc);
    assert_shell(
        "TopoShapeExpansion",
        &open,
        0.4 + 0.01 * PI,
        8.8 + 0.22 * PI,
        [14, 36, 24],
    );
    let area = summarize(&open.shape).unwrap().area;
    assert!((area - 9.4911509).abs() <= 1e-6, "FreeCAD's value: {area}");

    // Part's TopoShapeTest.testTopoShapeMakeThickness: Box1, 1 × 2 × 2, its x = 0 and x = 1
    // faces removed, 0.1 outward with the arc (FreeCAD pins 74 names: 14 + 36 + 24). By
    // hand: the four faces inside (8) and their offsets (8), four quarter tubes r 0.1, 1
    // long (0.2π), and two caps, a 2.2 square with corners rounded r 0.1 less the 2 square
    // (0.8 + 0.01π each): 17.6 + 0.22π; its volume the caps' section times 1.
    let box1 = shelled(&block(1.0, 2.0, 2.0), &[1, 2], 0.1, ThickJoin::Arc);
    assert_shell(
        "TopoShapeTest",
        &box1,
        0.8 + 0.01 * PI,
        17.6 + 0.22 * PI,
        [14, 36, 24],
    );
}

#[test]
fn a_located_solid_is_shelled_where_it_is() {
    // FreeCAD's issue 5829 (main's d8d85f05ff) is about a placed base; Silico's moved shapes
    // are located ones. The same 3,392, the box moved by (5, 7, 9).
    let moved = silico_kernel::translate(&cube(20.0), [5.0, 7.0, 9.0]).unwrap();
    let built = shelled(&moved.shape, &[TOP], -2.0, ThickJoin::Arc);
    assert_shell("moved", &built, 3392.0, 3552.0, [11, 24, 16]);
    let [low, high] = summarize(&built.shape).unwrap().bounds.unwrap();
    assert_near("moved: low", low, [5.0, 7.0, 9.0]);
    assert_near("moved: high", high, [25.0, 27.0, 29.0]);
}

/// The face of `d` numbered `n` (from 1).
fn face(d: &Description, n: u32) -> &silico_protocol::FaceDescription {
    &d.faces[n as usize - 1]
}

/// The plane's outward normal of a planar face.
fn normal(f: &silico_protocol::FaceDescription) -> [f64; 3] {
    match f.surface {
        Surface::Plane { normal, .. } => normal,
        ref other => panic!("not a plane: {other:?}"),
    }
}

/// The one element a fate lists in `list`, and that it's the only one.
fn only(list: &[silico_protocol::Reported], kind: ElementKind) -> u32 {
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].element.kind, kind);
    list[0].element.index
}

/// `point`, on the 20 cube's top, moved 2 in from each side of the cube it lies on (x or y
/// at 0 or 20), as the rim's inner edge and corner lie from the top's.
fn inward(point: [f64; 3]) -> [f64; 3] {
    let step = |c: f64| {
        if c == 0.0 {
            2.0
        } else if c == 20.0 {
            18.0
        } else {
            c
        }
    };
    [step(point[0]), step(point[1]), point[2]]
}

#[test]
fn the_cubes_history_inward_is_every_entry_by_hand() {
    let input = cube(20.0);
    let before = describe_whole(&input).unwrap();
    let built = shelled(&input, &[TOP], -2.0, ThickJoin::Arc);
    let after = describe_whole(&built.shape).unwrap();
    assert_eq!(built.history.inputs.len(), 1);
    let fates = &built.history.inputs[0];
    assert_eq!(
        [fates.faces.len(), fates.edges.len(), fates.vertices.len()],
        [6, 12, 8]
    );
    // Each side and the bottom: kept where it was, and its offset generated, 2 inside it,
    // facing the other way (into the cavity), of 16 × 18 (a side) or 16 × 16 (the floor),
    // its centre 2 in from the face's and, for a side, 1 up (the cavity runs z = 2 to 20).
    for n in 1..=5u32 {
        let fate = &fates.faces[n as usize - 1];
        let source = face(&before, n);
        let kept = fate.kept.expect("a face kept");
        assert!(fate.modified.is_empty(), "Face{n} isn't modified");
        assert_eq!(
            face(&after, kept).centroid,
            source.centroid,
            "Face{n} kept in place"
        );
        let offset = face(&after, only(&fate.generated, ElementKind::Face));
        let out = normal(source);
        assert_near(
            &format!("Face{n}'s offset faces in"),
            normal(offset),
            out.map(|c| -c),
        );
        let floor = n == 5;
        let want = std::array::from_fn(|i| {
            let moved = source.centroid[i] - 2.0 * out[i];
            if i == 2 && !floor { moved + 1.0 } else { moved }
        });
        assert_near(&format!("Face{n}'s offset's centre"), offset.centroid, want);
        let area = if floor { 256.0 } else { 288.0 };
        assert_close(
            &format!("Face{n}'s offset's area"),
            offset.area,
            area,
            PRECISE,
        );
    }
    // The top: removed, so not kept, and modified into the rim: the top's plane, a 20 square
    // less the cavity's 16 one, centred where the top was.
    let top = &fates.faces[TOP as usize - 1];
    assert_eq!(top.kept, None);
    assert!(top.generated.is_empty());
    let rim = face(&after, only(&top.modified, ElementKind::Face));
    assert_near("the rim faces up", normal(rim), [0.0, 0.0, 1.0]);
    assert_near("the rim's centre", rim.centroid, [10.0, 10.0, 20.0]);
    assert_close("the rim's area", rim.area, 144.0, PRECISE);
    // Every edge and vertex is kept where it was. The top's four edges each generate the
    // rim's inner edge, 2 in from it and 16 long; its four corners each generate the rim's
    // inner corner; nothing else generates or is modified.
    for (n, fate) in (1u32..).zip(&fates.edges) {
        let source = &before.edges[n as usize - 1];
        let kept = fate.kept.expect("every edge kept");
        assert_eq!(
            after.edges[kept as usize - 1].middle,
            source.middle,
            "Edge{n}"
        );
        assert!(fate.modified.is_empty(), "Edge{n} isn't modified");
        let on_top = source.start[2] == 20.0 && source.end[2] == 20.0;
        if on_top {
            let inner = &after.edges[only(&fate.generated, ElementKind::Edge) as usize - 1];
            assert_eq!(inner.curve, EdgeCurve::Line);
            assert_close(
                &format!("Edge{n}'s inner edge"),
                inner.length,
                16.0,
                PRECISE,
            );
            assert_near(
                &format!("Edge{n}'s inner middle"),
                inner.middle,
                inward(source.middle),
            );
        } else {
            assert!(fate.generated.is_empty(), "Edge{n} generates nothing");
        }
    }
    for (n, fate) in (1u32..).zip(&fates.vertices) {
        let source = before.vertices[n as usize - 1];
        let kept = fate.kept.expect("every vertex kept");
        assert_eq!(after.vertices[kept as usize - 1], source, "Vertex{n}");
        assert!(fate.modified.is_empty(), "Vertex{n} isn't modified");
        if source[2] == 20.0 {
            let corner = after.vertices[only(&fate.generated, ElementKind::Vertex) as usize - 1];
            assert_near(&format!("Vertex{n}'s inner corner"), corner, inward(source));
        } else {
            assert!(fate.generated.is_empty(), "Vertex{n} generates nothing");
        }
    }
}

#[test]
fn the_cubes_history_outward_is_every_entry_by_hand() {
    // 2 outward with the intersection join: every face but the top kept and generating its
    // offset 2 outside it, of 24 × 22 (a side) or 24 × 24 (the bottom); every edge and vertex
    // kept and generating its offset's; the top modified into the rim (24² − 20²).
    let input = cube(20.0);
    let before = describe_whole(&input).unwrap();
    let built = shelled(&input, &[TOP], 2.0, ThickJoin::Intersection);
    let after = describe_whole(&built.shape).unwrap();
    let fates = &built.history.inputs[0];
    for n in 1..=5u32 {
        let fate = &fates.faces[n as usize - 1];
        let source = face(&before, n);
        assert_eq!(face(&after, fate.kept.unwrap()).centroid, source.centroid);
        let offset = face(&after, only(&fate.generated, ElementKind::Face));
        let out = normal(source);
        let bottom = n == 5;
        let want = std::array::from_fn(|i| {
            let moved = source.centroid[i] + 2.0 * out[i];
            if i == 2 && !bottom {
                moved - 1.0
            } else {
                moved
            }
        });
        assert_near(&format!("Face{n}'s offset's centre"), offset.centroid, want);
        let area = if bottom { 576.0 } else { 528.0 };
        assert_close(
            &format!("Face{n}'s offset's area"),
            offset.area,
            area,
            PRECISE,
        );
    }
    let rim = face(&after, only(&fates.faces[5].modified, ElementKind::Face));
    assert_close("the rim's area", rim.area, 176.0, PRECISE);
    for fate in fates.edges.iter().chain(&fates.vertices) {
        assert!(fate.kept.is_some() && fate.modified.is_empty());
        assert_eq!(fate.generated.len(), 1, "{fate:?}");
    }
}

#[test]
fn faces_are_a_set() {
    // In either order, the same bytes and history: the top and bottom (where OCCT's result
    // happens not to follow the order) and the x = 0 face and the top (where, given them as
    // they come, it does: the review's probe).
    let input = cube(20.0);
    for (faces, thickness) in [([5, TOP], -2.0), ([1, TOP], -1.0), ([1, TOP], 1.0)] {
        for join in [ThickJoin::Arc, ThickJoin::Intersection] {
            let one = shelled(&input, &faces, thickness, join);
            let other = shelled(&input, &[faces[1], faces[0]], thickness, join);
            let what = format!("{faces:?} at {thickness}, {join:?}");
            assert_eq!(
                silico_kernel::to_brep(&one.shape).unwrap(),
                silico_kernel::to_brep(&other.shape).unwrap(),
                "{what}"
            );
            assert_eq!(one.history, other.history, "{what}");
        }
    }
}

/// The drilled block of docs/ports/shell.md §0: 57.5 × 40 × 27.5, two blind holes r 0.75, 40
/// deep along x, their floors at x = 11.25 (their axes at (y, z) = (5, 16.25), (10, 21.25)).
fn drilled_block() -> Shape {
    let mut block = silico_kernel::translate(&block(57.5, 40.0, 27.5), [-28.75, -20.0, 0.0])
        .unwrap()
        .shape;
    for [y, z] in [[5.0, 16.25], [10.0, 21.25]] {
        let hole = make(&Primitive::Cylinder {
            radius: 0.75,
            height: 40.0,
        })
        .unwrap();
        // The cylinder stands up z from the origin: turned to run along x, then placed.
        let placed = silico_kernel::copies(
            silico_protocol::CopiesOp::Cut,
            &block,
            &hole,
            &[silico_protocol::Placement::TurnedAndMoved {
                axis: silico_protocol::Axis {
                    origin: [0.0; 3],
                    direction: [0.0, 1.0, 0.0],
                },
                angle: std::f64::consts::FRAC_PI_2,
                offset: [-28.75, y, z],
            }],
            false,
        )
        .unwrap();
        block = placed.shape;
    }
    block
}

#[test]
fn a_solid_inside_out_is_never_built() {
    // Both floors and the top removed, 1.95 inward: with patch 0001's order alone OCCT gives
    // a valid solid of volume −15,413.26, which is refused as invalid; with patch 0006 it's
    // right, 63,250 − 53.6 · 36.1 · 25.55 + 2π (2.7² − 0.75²) 38.05 − 2π 0.5625 · 1.95 by
    // hand. Never a solid inside out.
    let block = drilled_block();
    let s = summarize(&block).unwrap();
    assert_close(
        "the block",
        s.volume,
        63_250.0 - 2.0 * PI * 0.5625 * 40.0,
        PRECISE,
    );
    let floor = |[y, z]: [f64; 2]| {
        face_where(&block, |p| {
            (p[0] - 11.25).abs() <= 1e-9
                && ((p[1] - y) * (p[1] - y) + (p[2] - z) * (p[2] - z)).sqrt() <= 0.75 + 1e-9
        })
    };
    let top = face_where(&block, |p| (p[2] - 27.5).abs() <= 1e-9);
    let faces = [floor([5.0, 16.25]), floor([10.0, 21.25]), top];
    match thick_solid(&block, &faces, -1.95, ThickJoin::Arc) {
        Ok(built) => {
            let s = summarize(&built.shape).unwrap();
            assert!(s.valid);
            let by_hand = 63_250.0 - 53.6 * 36.1 * 25.55
                + 2.0 * PI * (2.7 * 2.7 - 0.75 * 0.75) * 38.05
                - 2.0 * PI * 0.5625 * 1.95;
            assert_close("the shell", s.volume, by_hand, PRECISE);
        }
        Err(e) => assert_eq!(
            e.refusal(),
            &Refusal::ResultInvalid {
                operation: Operation::ThickSolid,
                edges: Vec::new()
            }
        ),
    }
}

#[test]
fn a_wall_as_thick_as_the_solid_is_refused_and_one_a_little_thinner_built() {
    // A 20 × 20 × 4 plate, its top removed. At 4 inward nothing is hollowed: with the
    // intersection join OCCT calls valid a solid of the plate's volume with four offset faces
    // of no area, refused as invalid; with the arc it gives the plate back. At 3.9 it's a
    // cavity 12.2 square and 0.1 deep: 1,600 − 12.2² · 0.1.
    let plate = block(20.0, 20.0, 4.0);
    assert_eq!(
        refusal(&plate, &[TOP], -4.0, ThickJoin::Intersection),
        Refusal::ResultInvalid {
            operation: Operation::ThickSolid,
            edges: Vec::new()
        }
    );
    assert_eq!(
        refusal(&plate, &[TOP], -4.0, ThickJoin::Arc),
        Refusal::NothingOffset
    );
    // Its area: the bottom and the four outer sides (400 + 4 · 80), the rim (400 − 12.2²),
    // the cavity's floor (12.2²) and its sides (4 · 12.2 · 0.1); the cube's topology.
    for join in [ThickJoin::Arc, ThickJoin::Intersection] {
        assert_shell(
            &format!("{join:?}"),
            &shelled(&plate, &[TOP], -3.9, join),
            1600.0 - 12.2 * 12.2 * 0.1,
            400.0 + 4.0 * 80.0 + 400.0 + 4.0 * 12.2 * 0.1,
            [11, 24, 16],
        );
    }
    // Within twice OCCT's tolerance of the plate's thickness the intersection join leaves a
    // pocket too shallow for OCCT to tell from none, a tolerance on each side: refused as at 4.
    for (side, short) in [(20.0, 2e-8), (20.0, 1e-7), (20.0, 2e-7), (1000.0, 2e-7)] {
        assert_eq!(
            refusal(
                &block(side, side, 4.0),
                &[TOP],
                -(4.0 - short),
                ThickJoin::Intersection
            ),
            Refusal::ResultInvalid {
                operation: Operation::ThickSolid,
                edges: Vec::new()
            },
            "{side}, {short}"
        );
    }
    // Just past it the pocket is real, side − 8 + 2s square and s deep, and built: on this
    // plate, and on one 1,000 mm across, where a narrowness judged at the wrong scale of the
    // face would refuse it. Its area: the bottom and the rim with the pocket's floor (side²
    // each), the four outer sides (side · 4 each), and the pocket's four sides; its 11 faces,
    // and 20 edges and 12 vertices, for OCCT's intersection join merges each pair of the
    // pocket's short vertical edges' ends at every such depth (0.1 deep, as above, it keeps
    // all 24 and 16). Volume and area to 1e-12, so the pocket's width is pinned to microns.
    for (side, short) in [(20.0, 5e-7), (20.0, 1e-6), (1000.0, 1e-6)] {
        let what = format!("{side}, {short}");
        let pocket = side - 8.0 + 2.0 * short;
        let built = shelled(
            &block(side, side, 4.0),
            &[TOP],
            -(4.0 - short),
            ThickJoin::Intersection,
        );
        let s = summarize(&built.shape).unwrap();
        assert!(s.valid, "{what}");
        assert_eq!([s.faces, s.edges, s.vertices], [11, 20, 12], "{what}");
        assert_close(
            &format!("{what}: volume"),
            s.volume,
            side * side * 4.0 - pocket * pocket * short,
            1e-12,
        );
        assert_close(
            &format!("{what}: area"),
            s.area,
            2.0 * side * side + 4.0 * side * 4.0 + 4.0 * pocket * short,
            1e-12,
        );
    }
}

#[test]
fn a_thickness_past_a_faces_curvature_is_refused_naming_the_face() {
    // M6.9's refusal: a cylinder r 5 shelled 6 inward. OCCT builds it, valid, with the side
    // offset to a cylinder r 1, 4 from the side, not 6; the floor's offset is at 6.
    for join in [ThickJoin::Arc, ThickJoin::Intersection] {
        let refused = refusal(&cylinder(5.0, 10.0), &[2], -6.0, join);
        let Refusal::OffsetsOff { offsets, thickness } = &refused else {
            panic!("{join:?}: {refused:?}");
        };
        assert_eq!(*thickness, 6.0);
        assert_eq!(offsets.len(), 1, "{offsets:?}");
        let FaceOffset { face, distance } = offsets[0];
        assert_eq!(face, 1, "the side");
        assert!((distance - 4.0).abs() <= 1e-9, "{distance}");
        assert_eq!(refused.elements(), [ElementRef::face(1)]);
        assert_eq!(refused.parameter(), Some("thickness"));
    }
    // Short of the axis it's built (the cup, above); to it OCCT throws, as OCCT's failure.
    match refusal(&cylinder(5.0, 10.0), &[2], -5.0, ThickJoin::Arc) {
        Refusal::Occt { operation, .. } => assert_eq!(operation, Operation::ThickSolid),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_occt_builds_wrongly_or_not_at_all_is_refused_as_data() {
    let c = cube(20.0);
    // Past the middle: OCCT gives the cube back unchanged, no face offset.
    assert_eq!(
        refusal(&c, &[TOP], -11.0, ThickJoin::Arc),
        Refusal::NothingOffset
    );
    // To the middle: the walls meet, and OCCT's result is invalid (two shells).
    assert_eq!(
        refusal(&c, &[TOP], -10.0, ThickJoin::Arc),
        Refusal::ResultInvalid {
            operation: Operation::ThickSolid,
            edges: Vec::new()
        }
    );
    // As thick as the cube: OCCT isn't done.
    assert_eq!(
        refusal(&c, &[TOP], -20.0, ThickJoin::Arc),
        Refusal::OffsetNotDone {
            status: OffsetStatus::UnknownError
        }
    );
    // A cylinder's side removed: its top and bottom aren't connected.
    assert_eq!(
        refusal(&cylinder(5.0, 10.0), &[1], -1.0, ThickJoin::Arc),
        Refusal::OffsetNotDone {
            status: OffsetStatus::NotConnectedShell
        }
    );
    // Silico's resolution, 1 nm, inward: a wall OCCT can't make valid; outward, OCCT isn't
    // done (given the cube itself it throws instead, "gce_MakePln::Value() - no result": the
    // kernel gives it a copy of the topology, docs/ports/shell.md §2).
    assert_eq!(
        refusal(&c, &[TOP], -1e-6, ThickJoin::Arc),
        Refusal::ResultInvalid {
            operation: Operation::ThickSolid,
            edges: Vec::new()
        }
    );
    assert_eq!(
        refusal(&c, &[TOP], 1e-6, ThickJoin::Arc),
        Refusal::OffsetNotDone {
            status: OffsetStatus::UnknownError
        }
    );
}

#[test]
fn values_and_faces_a_thick_solid_cant_take_are_refused_before_occt() {
    let c = cube(20.0);
    let invalid =
        |faces: &[u32], thickness: f64| match refusal(&c, faces, thickness, ThickJoin::Arc) {
            Refusal::InvalidParameter { parameter, .. } => parameter,
            other => panic!("{other:?}"),
        };
    assert_eq!(invalid(&[TOP], 0.0), "thickness");
    assert_eq!(invalid(&[TOP], f64::NAN), "thickness");
    assert_eq!(invalid(&[TOP], 2e6), "thickness");
    assert_eq!(invalid(&[], -2.0), "faces");
    assert_eq!(invalid(&[TOP, 3, TOP], -2.0), "faces");
    assert_eq!(
        refusal(&c, &[7], -2.0, ThickJoin::Arc),
        Refusal::ElementMissing {
            parameter: "faces".to_owned(),
            element: ElementRef::face(7),
            count: 6
        }
    );
    assert_eq!(
        refusal(&c, &[0], -2.0, ThickJoin::Arc),
        Refusal::ElementMissing {
            parameter: "faces".to_owned(),
            element: ElementRef::face(0),
            count: 6
        }
    );
    // Every face: OCCT gives the cube back unchanged.
    assert_eq!(
        refusal(&c, &[1, 2, 3, 4, 5, 6], -2.0, ThickJoin::Arc),
        Refusal::EveryFaceRemoved { faces: 6 }
    );
    // Two cubes apart, fused: two solids.
    let apart = silico_kernel::translate(&cube(20.0), [40.0, 0.0, 0.0]).unwrap();
    let two = silico_kernel::boolean(BooleanOp::Fuse, &c, &apart.shape).unwrap();
    assert_eq!(
        refusal(&two.shape, &[TOP], -2.0, ThickJoin::Arc),
        Refusal::NotOneSolid {
            operation: Operation::ThickSolid,
            solids: 2,
            loose: LooseElements::default()
        }
    );
}

#[test]
fn every_refusal_reads_as_its_kind() {
    let c = cube(20.0);
    let kind = |faces: &[u32], thickness: f64| {
        thick_solid(&c, faces, thickness, ThickJoin::Arc)
            .err()
            .unwrap()
            .kind()
    };
    assert_eq!(
        kind(&[1, 2, 3, 4, 5, 6], -2.0),
        KernelErrorKind::InvalidInput
    );
    assert_eq!(kind(&[TOP], -11.0), KernelErrorKind::Failed);
    assert_eq!(kind(&[TOP], -20.0), KernelErrorKind::Failed);
    assert_eq!(kind(&[TOP], -10.0), KernelErrorKind::InvalidResult);
    let side = thick_solid(&cylinder(5.0, 10.0), &[2], -6.0, ThickJoin::Arc)
        .err()
        .unwrap();
    assert_eq!(side.kind(), KernelErrorKind::Failed);
    assert_eq!(side.elements(), ["Face1"]);
    assert!(
        side.message().contains("Face1's lies 4 mm from it"),
        "{}",
        side.message()
    );
}

/// A cube of `side` through the worker, its top removed and `thickness` thick.
fn request(c: &ShapeData, thickness: f64) -> KernelRequest<BuiltData> {
    KernelRequest::thick_solid(c, &[TOP], thickness, ThickJoin::Arc).unwrap()
}

#[test]
fn through_the_worker_a_refusal_is_data_and_the_bytes_are_the_same_everywhere() {
    let mut k = kernel();
    let c = k
        .make(Primitive::Box {
            dx: 20.0,
            dy: 20.0,
            dz: 20.0,
        })
        .unwrap();
    let first = k.run(request(&c, -2.0)).unwrap();
    let again = k.run(request(&c, -2.0)).unwrap();
    let mut other = kernel();
    let elsewhere = other.run(request(&c, -2.0)).unwrap();
    let pool = KernelPool::start_workers(std::path::Path::new(WORKER), 1).unwrap();
    let pooled = match pool
        .submit(Generation(0), request(&c, -2.0))
        .wait_timeout(Duration::from_secs(60))
    {
        Ok(Outcome::Done(result)) => result.unwrap(),
        Ok(Outcome::Superseded) => panic!("superseded"),
        Err(_) => panic!("no outcome within a minute"),
    };
    for (what, made) in [
        ("again", &again),
        ("on another worker", &elsewhere),
        ("in the pool", &pooled),
    ] {
        assert_eq!(made.shape, first.shape, "{what}: the B-rep");
        assert_eq!(made.history, first.history, "{what}: the history");
    }
    assert_close(
        "volume",
        k.summarize(&first.shape).unwrap().volume,
        3392.0,
        PRECISE,
    );
    // The cylinder at −6, refused by the worker as data: the core's error names the side.
    let cyl = k
        .make(Primitive::Cylinder {
            radius: 5.0,
            height: 10.0,
        })
        .unwrap();
    let error = k.thick_solid(&cyl, &[2], -6.0, ThickJoin::Arc).unwrap_err();
    assert_eq!(error.code(), ErrorCode::KernelFailed);
    assert_eq!(error.elements(), ["Face1"]);
    assert_eq!(error.parameter(), Some("thickness"));
    // The worker is still there.
    assert!(k.thick_solid(&c, &[TOP], -2.0, ThickJoin::Arc).is_ok());
}

#[test]
fn values_the_core_can_judge_are_refused_before_sending() {
    let mut k = kernel();
    let c = k
        .make(Primitive::Box {
            dx: 20.0,
            dy: 20.0,
            dz: 20.0,
        })
        .unwrap();
    let sent = k.requests_sent();
    for (faces, thickness, parameter) in [
        (vec![TOP], 0.0, "thickness"),
        (vec![TOP], 1e-8, "thickness"),
        (vec![], -2.0, "faces"),
        (vec![TOP, TOP], -2.0, "faces"),
    ] {
        let Err(error) = KernelRequest::thick_solid(&c, &faces, thickness, ThickJoin::Arc) else {
            panic!("{faces:?} at {thickness} was sent");
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.parameter(), Some(parameter));
    }
    assert_eq!(k.requests_sent(), sent, "nothing reached the worker");
}

#[test]
fn fates_of_a_removed_face_are_only_its_rim() {
    // Two faces removed: each modified into its own rim, neither kept nor generating.
    let built = shelled(&cube(20.0), &[5, TOP], -2.0, ThickJoin::Arc);
    let fates = &built.history.inputs[0].faces;
    for removed in [5usize, 6] {
        let fate: &ElementFate = &fates[removed - 1];
        assert_eq!(fate.kept, None);
        assert!(fate.generated.is_empty());
        assert_eq!(fate.modified.len(), 1);
    }
}
