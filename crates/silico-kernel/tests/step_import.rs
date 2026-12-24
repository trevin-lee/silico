//! STEP files read on OCCT (docs/ports/step-import.md): a file's bytes to its solids by the
//! STEP worker, each counted at each place its assembly puts it, in millimetres, healed, and
//! either sound or what came instead. The files are written by hand (`step_text`) or by
//! Silico's own export, so what each states is known: volumes and centres are by hand, and an
//! entity's number is the one the file gives it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use super::exported::data;
use super::kernel::step;
use super::step_text::{Angle, Length, StepText, box_of};

use silico_core::ErrorCode;
use silico_core::step_worker::{StepReader, StepWorkers};
use silico_kernel::{BooleanOp, Primitive, Shape, boolean, make, make_box, translate};
use silico_protocol::{
    Blob, EdgeCurve, ExportStep, ReadSolid, SolidFault, StepCame, StepLoose, StepPart, StepRead,
    StepSolid, Surface, step_encoded,
};

const NOTHING: StepLoose = StepLoose {
    solids: 0,
    shells: 0,
    faces: 0,
    wires: 0,
    edges: 0,
    vertices: 0,
};

fn read(file: Vec<u8>) -> StepRead {
    step().read_step(Blob::inline(file)).unwrap()
}

/// The solid that came, sound.
#[track_caller]
fn sound(solid: &StepSolid) -> &ReadSolid {
    match &solid.came {
        StepCame::Solid(read) => read,
        other => panic!("solid #{} came as {other:?}", solid.entity),
    }
}

#[track_caller]
fn close(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-9 * want.abs().max(1.0),
        "{got} is not {want}"
    );
}

#[track_caller]
fn close_point(got: [f64; 3], want: [f64; 3]) {
    for (got, want) in got.into_iter().zip(want) {
        close(got, want);
    }
}

/// `parts`, each a shape and its name, as Silico's own export writes them.
fn exported(parts: &[(&Shape, &str)]) -> Vec<u8> {
    let parts = parts
        .iter()
        .map(|&(shape, name)| StepPart {
            shape: data(shape),
            id: String::new(),
            name: step_encoded(name),
        })
        .collect();
    let file = step()
        .export_step(ExportStep {
            parts,
            assembly: "parts".to_owned(),
            file_name: "parts.silico".to_owned(),
        })
        .unwrap();
    file.step.as_bytes().to_vec()
}

#[test]
fn a_box_is_one_solid_with_its_product_and_its_elements_described() {
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0, 20.0, 30.0]);
    file.part("Base plate", &[block]);
    let read = read(file.bytes());
    assert_eq!(read.solids.len(), 1);
    assert_eq!(read.loose, NOTHING);
    assert_eq!(
        (read.unplaced, read.triangulated, read.other_files),
        (0, 0, 0)
    );
    let solid = &read.solids[0];
    assert_eq!(solid.entity, block);
    assert_eq!(solid.product, "Base plate");
    let solid = sound(solid);
    close(solid.summary.volume, 6000.0);
    close(solid.summary.area, 2200.0);
    close_point(solid.summary.center, [5.0, 10.0, 15.0]);
    assert_eq!(solid.shape.valid(), Some(true));
    assert_eq!(
        (
            solid.summary.faces,
            solid.summary.edges,
            solid.summary.vertices
        ),
        (6, 12, 8)
    );
    // The faces in the file's order, each its plane's normal out and its area.
    let faces: Vec<([f64; 3], f64)> = solid
        .description
        .faces
        .iter()
        .map(|face| match face.surface {
            Surface::Plane { normal, .. } => (normal, face.area),
            ref other => panic!("{other:?}"),
        })
        .collect();
    let stated = [
        ([-1.0, 0.0, 0.0], 600.0),
        ([1.0, 0.0, 0.0], 600.0),
        ([0.0, -1.0, 0.0], 300.0),
        ([0.0, 1.0, 0.0], 300.0),
        ([0.0, 0.0, -1.0], 200.0),
        ([0.0, 0.0, 1.0], 200.0),
    ];
    assert_eq!(faces.len(), stated.len());
    for (&(normal, area), (out, size)) in faces.iter().zip(stated) {
        close_point(normal, out);
        close(area, size);
    }
    // Its topology is a box's: four edges a face, two vertices an edge, each edge of two
    // faces, all of one solid.
    let topology = &solid.topology;
    assert!(topology.face_edges.iter().all(|edges| edges.len() == 4));
    assert!(topology.edge_vertices.iter().all(|ends| ends.len() == 2));
    let mut met = [0; 12];
    for edge in topology.face_edges.iter().flatten() {
        met[*edge as usize - 1] += 1;
    }
    assert_eq!(met, [2; 12]);
    assert_eq!(topology.solid_faces, [vec![1, 2, 3, 4, 5, 6]]);
    assert!(
        solid
            .description
            .edges
            .iter()
            .all(|edge| edge.curve == EdgeCurve::Line)
    );
}

#[test]
fn a_box_is_the_same_in_every_unit_its_lengths_are_written_in() {
    // 10 × 20 × 30 mm, with its least corner at (100, 200, 300) mm, written in each unit.
    for (length, millimetres) in [
        (Length::Metre(".MILLI."), 1.0),
        (Length::Metre(".CENTI."), 10.0),
        (Length::Metre("$"), 1000.0),
        (Length::Metre(".MICRO."), 0.001),
        (Length::Converted("INCH", 25.4), 25.4),
        (Length::Converted("FOOT", 304.8), 304.8),
        // By its factor, never its name.
        (Length::Converted("", 25.4), 25.4),
        (Length::Converted("METRE", 2.0), 2.0),
    ] {
        let mut file = StepText::in_units(length, Angle::Radian);
        let block = file.block(
            [100.0, 200.0, 300.0].map(|x| x / millimetres),
            [10.0, 20.0, 30.0].map(|x| x / millimetres),
        );
        file.part("Block", &[block]);
        let read = read(file.bytes());
        assert_eq!(read.solids.len(), 1, "{length:?}");
        let solid = sound(&read.solids[0]);
        close(solid.summary.volume, 6000.0);
        close_point(solid.summary.center, [105.0, 210.0, 315.0]);
    }
}

#[test]
fn parts_in_two_units_each_come_in_their_own() {
    let mut file = StepText::new();
    let metric = file.block([0.0; 3], [10.0; 3]);
    file.part("Metric", &[metric]);
    file.set_units(Length::Converted("INCH", 25.4), Angle::Radian);
    let inch = file.block([0.0; 3], [1.0; 3]);
    file.part("Imperial", &[inch]);
    let read = read(file.bytes());
    let volumes: Vec<(u32, &str, f64)> = read
        .solids
        .iter()
        .map(|solid| {
            (
                solid.entity,
                solid.product.as_str(),
                sound(solid).summary.volume,
            )
        })
        .collect();
    assert_eq!(volumes.len(), 2);
    assert_eq!((volumes[0].0, volumes[0].1), (metric, "Metric"));
    close(volumes[0].2, 1000.0);
    assert_eq!((volumes[1].0, volumes[1].1), (inch, "Imperial"));
    close(volumes[1].2, 25.4 * 25.4 * 25.4);
}

#[test]
fn several_solids_of_one_product_come_in_the_files_order() {
    let mut file = StepText::new();
    // Not in order of size, so an order by anything but the file's would show.
    let sizes = [20.0, 10.0, 30.0];
    let solids: Vec<u32> = sizes
        .iter()
        .zip([0.0, 100.0, 200.0])
        .map(|(&size, x)| file.block([x, 0.0, 0.0], [size; 3]))
        .collect();
    file.part("Cubes", &solids);
    let read = read(file.bytes());
    assert_eq!(read.solids.len(), 3);
    for ((solid, entity), size) in read.solids.iter().zip(solids).zip(sizes) {
        assert_eq!(solid.entity, entity);
        assert_eq!(solid.product, "Cubes");
        close(sound(solid).summary.volume, size * size * size);
    }
}

#[test]
fn an_assembly_puts_its_part_at_each_place_each_a_solid_of_its_own() {
    // A 10 × 20 × 30 block placed twice: moved 100 along x, and turned a quarter about z
    // with its corner at (0, 500, 0). Its centre is at (105, 10, 15), and, x and y turned to
    // (−y, x), at (−10, 505, 15).
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0, 20.0, 30.0]);
    let part = file.part("Block", &[block]);
    let root = file.part("Assembly", &[]);
    let moved = file.placement([100.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    file.place(root, part, moved);
    let turned = file.placement([0.0, 500.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    file.place(root, part, turned);
    let read = read(file.bytes());
    assert_eq!(read.solids.len(), 2);
    assert_eq!((read.loose, read.unplaced), (NOTHING, 0));
    for (solid, center) in read
        .solids
        .iter()
        .zip([[105.0, 10.0, 15.0], [-10.0, 505.0, 15.0]])
    {
        assert_eq!(solid.entity, block);
        assert_eq!(solid.product, "Block");
        close(sound(solid).summary.volume, 6000.0);
        close_point(sound(solid).summary.center, center);
    }
}

#[test]
fn an_assembly_of_assemblies_counts_a_part_at_each_way_down_to_it() {
    // A pair of cubes, 100 apart along x, placed twice, 1000 apart along y: four, in the
    // order the file's placements come.
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [10.0; 3]);
    let cube = file.part("Cube", &[cube]);
    let pair = file.part("Pair", &[]);
    let root = file.part("Root", &[]);
    for x in [0.0, 100.0] {
        let to = file.placement([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        file.place(pair, cube, to);
    }
    for y in [0.0, 1000.0] {
        let to = file.placement([0.0, y, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        file.place(root, pair, to);
    }
    let read = read(file.bytes());
    let mut centers: Vec<[f64; 3]> = read
        .solids
        .iter()
        .map(|solid| {
            assert_eq!(solid.product, "Cube");
            sound(solid).summary.center
        })
        .collect();
    assert_eq!(centers.len(), 4);
    centers.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    for (center, (x, y)) in
        centers
            .into_iter()
            .zip([(5.0, 5.0), (105.0, 5.0), (5.0, 1005.0), (105.0, 1005.0)])
    {
        close_point(center, [x, y, 5.0]);
    }
}

#[test]
fn a_mapped_items_solids_are_placed_and_named_by_the_part_that_maps_them() {
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0, 20.0, 30.0]);
    let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
    let to = file.placement([100.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let item = file.mapped(shape, to);
    let mapping = file.representation("SHAPE_REPRESENTATION", &[item]);
    file.product("Mapped", mapping);
    let read = read(file.bytes());
    assert_eq!(read.solids.len(), 1, "{read:?}");
    assert_eq!(read.solids[0].entity, block);
    assert_eq!(read.solids[0].product, "Mapped");
    let solid = sound(&read.solids[0]);
    close(solid.summary.volume, 6000.0);
    close_point(solid.summary.center, [105.0, 10.0, 15.0]);
}

#[test]
fn a_cones_angle_is_read_in_the_files_unit() {
    // A frustum of radii 10 and 5, 5 high (its side at 45°): π·5/3·(100 + 50 + 25).
    for (angle, half) in [(Angle::Radian, PI / 4.0), (Angle::Degree, 45.0)] {
        let mut file = StepText::in_units(Length::Metre(".MILLI."), angle);
        let cone = file.frustum(10.0, 5.0, half);
        file.part("Cone", &[cone]);
        let read = read(file.bytes());
        let solid = sound(&read.solids[0]);
        close(solid.summary.volume, 875.0 * PI / 3.0);
        let halves: Vec<f64> = solid
            .description
            .faces
            .iter()
            .filter_map(|face| match face.surface {
                Surface::Cone { half_angle, .. } => Some(half_angle.abs()),
                _ => None,
            })
            .collect();
        assert_eq!(halves.len(), 1, "{angle:?}");
        close(halves[0], PI / 4.0);
    }
}

#[test]
fn what_silico_exports_reads_back_the_same_size() {
    let pin = make(&Primitive::Cylinder {
        radius: 10.0,
        height: 10.0,
    })
    .unwrap();
    let ball = make(&Primitive::Sphere { radius: 5.0 }).unwrap();
    // A 40 × 30 × 20 block with a ⌀6 hole through its 20: 24000 − 180π.
    let drill = make(&Primitive::Cylinder {
        radius: 3.0,
        height: 20.0,
    })
    .unwrap();
    let drill = translate(&drill, [10.0, 15.0, 0.0]).unwrap().shape;
    let block = make_box(40.0, 30.0, 20.0).unwrap();
    let plate = boolean(BooleanOp::Cut, &block, &drill).unwrap().shape;
    for (shape, volume) in [
        (&pin, 1000.0 * PI),
        (&ball, 500.0 * PI / 3.0),
        (&plate, 24000.0 - 180.0 * PI),
    ] {
        let read = read(exported(&[(shape, "Klötzchen")]));
        assert_eq!(read.solids.len(), 1);
        assert_eq!(read.solids[0].product, "Klötzchen");
        close(sound(&read.solids[0]).summary.volume, volume);
    }
    // Two parts are an assembly of two products, in their order.
    let both = read(exported(&[(&pin, "Pin"), (&plate, "Plate")]));
    let names: Vec<&str> = both.solids.iter().map(|s| s.product.as_str()).collect();
    assert_eq!(names, ["Pin", "Plate"]);
}

/// Three cubes in one part, 10, 20, and 30 across, the second as `change` leaves its faces.
fn cubes(change: impl FnOnce(&mut StepText, Vec<u32>) -> u32) -> (Vec<u8>, [u32; 3]) {
    let mut file = StepText::new();
    let first = file.block([0.0; 3], [10.0; 3]);
    let (corners, faces) = box_of([100.0, 0.0, 0.0], [20.0; 3]);
    let faces = file.faces(&corners, &faces);
    let second = change(&mut file, faces);
    let third = file.block([200.0, 0.0, 0.0], [30.0; 3]);
    file.part("Cubes", &[first, second, third]);
    (file.bytes(), [first, second, third])
}

/// The first and the third of three cubes, sound, and the second as it came.
#[track_caller]
fn between(read: &StepRead, stated: [u32; 3]) -> &StepCame {
    assert_eq!(read.solids.len(), 3, "{read:?}");
    let entities: Vec<u32> = read.solids.iter().map(|solid| solid.entity).collect();
    assert_eq!(entities, stated);
    close(sound(&read.solids[0]).summary.volume, 1000.0);
    close(sound(&read.solids[2]).summary.volume, 27000.0);
    assert_eq!((read.loose, read.unplaced), (NOTHING, 0));
    &read.solids[1].came
}

#[test]
fn a_solid_with_a_face_missing_fails_alone_and_the_next_keeps_its_number() {
    let (file, stated) = cubes(|file, mut faces| {
        faces.pop();
        file.solid(&faces)
    });
    let read = read(file);
    let came = between(&read, stated);
    assert_eq!(came, &StepCame::Faulty(SolidFault::Open));
}

#[test]
fn a_solid_of_nothing_fails_alone_and_the_next_keeps_its_number() {
    // Its shell names an entity that isn't one: nothing comes of it.
    let (file, stated) = cubes(|file, _| {
        let point = file.point([0.0; 3]);
        file.add(format!("MANIFOLD_SOLID_BREP('',#{point})"))
    });
    let read = read(file);
    let came = between(&read, stated);
    assert_eq!(came, &StepCame::Otherwise(NOTHING));
}

#[test]
fn a_solid_that_fails_fails_at_every_place_its_assembly_puts_it() {
    // A part of a sound cube and a solid of nothing, placed twice: four numbers.
    let mut file = StepText::new();
    let good = file.block([0.0; 3], [10.0; 3]);
    let point = file.point([0.0; 3]);
    let bad = file.add(format!("MANIFOLD_SOLID_BREP('',#{point})"));
    let part = file.part("Part", &[bad, good]);
    let root = file.part("Root", &[]);
    for x in [0.0, 100.0] {
        let to = file.placement([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        file.place(root, part, to);
    }
    let read = read(file.bytes());
    let came: Vec<(u32, bool)> = read
        .solids
        .iter()
        .map(|solid| (solid.entity, matches!(solid.came, StepCame::Solid(_))))
        .collect();
    assert_eq!(
        came,
        [(bad, false), (good, true), (bad, false), (good, true)]
    );
    close_point(sound(&read.solids[1]).summary.center, [5.0; 3]);
    close_point(sound(&read.solids[3]).summary.center, [105.0, 5.0, 5.0]);
    assert_eq!((read.loose, read.unplaced), (NOTHING, 0));
}

#[test]
fn a_solid_past_a_kilometre_fails_alone() {
    // In metres: its greatest corner 1000.01 m out, along y.
    let mut file = StepText::in_units(Length::Metre("$"), Angle::Radian);
    let near = file.block([0.0; 3], [1.0; 3]);
    let far = file.block([0.0, 1000.0, 0.0], [0.01; 3]);
    let edge = file.block([0.0, 999.0, 0.0], [1.0; 3]);
    file.part("Far", &[near, far, edge]);
    let read = read(file.bytes());
    close(sound(&read.solids[0]).summary.volume, 1e9);
    match &read.solids[1].came {
        StepCame::Faulty(SolidFault::Far { distance }) => close(*distance, 1_000_010.0),
        other => panic!("{other:?}"),
    }
    // One that reaches a kilometre and no more is sound, if OCCT's bounds are tight.
    close(sound(&read.solids[2]).summary.volume, 1e9);
}

#[test]
fn what_isnt_a_solid_is_counted_and_left_out() {
    // A box's six faces in a surface model, beside a cube; and a part of two lines and a
    // point, no solid.
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [10.0; 3]);
    let (corners, faces) = box_of([100.0, 0.0, 0.0], [20.0; 3]);
    let mut faces = file.faces(&corners, &faces);
    faces.pop();
    let faces: Vec<String> = faces.iter().map(|face| format!("#{face}")).collect();
    let shell = file.add(format!("OPEN_SHELL('',({}))", faces.join(",")));
    let surfaces = file.add(format!("SHELL_BASED_SURFACE_MODEL('',(#{shell}))"));
    file.part("Cube and shell", &[cube]);
    let shape = file.representation("MANIFOLD_SURFACE_SHAPE_REPRESENTATION", &[surfaces]);
    file.product("Shell", shape);
    let read = read(file.bytes());
    assert_eq!(read.solids.len(), 1);
    close(sound(&read.solids[0]).summary.volume, 1000.0);
    assert_eq!(
        read.loose,
        StepLoose {
            shells: 1,
            ..NOTHING
        }
    );
}

#[test]
fn a_solid_the_file_never_places_is_counted() {
    // One in no product; one whose part an assembly uses without saying where; one placed.
    let mut file = StepText::new();
    let lost = file.block([0.0; 3], [10.0; 3]);
    file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[lost]);
    let used = file.block([0.0; 3], [20.0; 3]);
    let used = file.part("Used", &[used]);
    let placed = file.block([0.0; 3], [30.0; 3]);
    let placed_part = file.part("Placed", &[placed]);
    let root = file.part("Root", &[]);
    let to = file.placement([100.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    file.place(root, placed_part, to);
    file.use_unplaced(root, used);
    let read = read(file.bytes());
    let entities: Vec<u32> = read.solids.iter().map(|solid| solid.entity).collect();
    assert_eq!(entities, [placed], "{read:?}");
    assert_eq!(read.unplaced, 2);
}

#[test]
fn a_file_with_no_solid_reads_and_says_what_it_holds() {
    let mut file = StepText::new();
    let at = file.point([1.0, 2.0, 3.0]);
    let set = file.add(format!("GEOMETRIC_CURVE_SET('',(#{at}))"));
    let shape = file.representation(
        "GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION",
        &[set],
    );
    file.product("Point", shape);
    let read = read(file.bytes());
    assert_eq!(read.solids, []);
    assert_eq!(
        read.loose,
        StepLoose {
            vertices: 1,
            ..NOTHING
        }
    );
}

#[test]
fn a_read_is_the_same_bytes_in_one_worker_and_in_another_after_any_other() {
    let mut file = StepText::new();
    let cone = file.frustum(10.0, 5.0, PI / 4.0);
    let block = file.block([100.0, 0.0, 0.0], [10.0, 20.0, 30.0]);
    file.part("Both", &[cone, block]);
    let file = || Blob::inline(file.bytes());
    let mut other = StepText::in_units(Length::Converted("INCH", 25.4), Angle::Degree);
    let part = other.block([0.0; 3], [1.0; 3]);
    other.part("Other", &[part]);
    let mut worker = step();
    let first = worker.read_step(file()).unwrap();
    worker.read_step(Blob::inline(other.bytes())).unwrap();
    assert_eq!(worker.read_step(file()).unwrap(), first);
    // A fresh worker for each read, as a document's import has.
    let workers = StepWorkers::new();
    let (again, identity) = workers.read_step(file(), &|_| {}).unwrap();
    assert_eq!(again, first);
    assert!(!identity.is_empty());
}

#[test]
fn a_read_stopped_as_it_starts_is_an_error_and_never_a_read() {
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    file.part("Block", &[block]);
    let stopped = StepWorkers::new()
        .read_step(Blob::inline(file.bytes()), &|stop| stop.stop())
        .unwrap_err();
    assert_eq!(stopped.code(), ErrorCode::WorkerCrashed, "{stopped:?}");
}
