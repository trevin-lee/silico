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
use silico_protocol::vec3::dot;
use silico_protocol::{
    Blob, EdgeCurve, ExportStep, LooseShapes, ReadSolid, ShapeCounts, SolidFault, StepCame,
    StepPart, StepPlace, StepRead, StepShape, StepSolid, Surface, step_encoded,
};

const NOTHING: LooseShapes = LooseShapes {
    shells: 0,
    faces: 0,
    wires: 0,
    edges: 0,
    vertices: 0,
};

fn read(file: Vec<u8>) -> StepRead {
    step().read_step(Blob::inline(file)).unwrap()
}

/// The solid that came of a shape, sound.
#[track_caller]
fn sound(shape: &StepShape) -> &ReadSolid {
    match &shape.came {
        StepCame::Solid(read) => read,
        other => panic!("solid #{} came as {other:?}", shape.entity),
    }
}

/// `point` of a shape's own frame, where `place` puts it.
fn there(place: StepPlace, point: [f64; 3]) -> [f64; 3] {
    place.0.map(|[x, y, z, by]| dot([x, y, z], point) + by)
}

/// Each solid of `read`, in order: its entity, its product, its volume, and where its centre
/// is. Every one sound.
#[track_caller]
fn solids(read: &StepRead) -> Vec<(u32, &str, f64, [f64; 3])> {
    read.placed()
        .map(|(StepSolid { place, far, .. }, shape)| {
            let summary = &sound(shape).summary;
            assert_eq!(*far, None);
            (
                shape.entity,
                shape.product.as_str(),
                summary.volume,
                there(*place, summary.center),
            )
        })
        .collect()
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
    assert_eq!((read.shapes.len(), read.loose), (1, NOTHING));
    assert_eq!(
        read.solids,
        [StepSolid {
            shape: 0,
            place: StepPlace::HERE,
            far: None
        }]
    );
    assert_eq!(
        (read.left_out.total, read.triangulated, read.other_files),
        (0, 0, 0)
    );
    let shape = &read.shapes[0];
    assert_eq!(shape.entity, block);
    assert_eq!(shape.product, "Base plate");
    let solid = sound(shape);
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
        let solid = sound(&read.shapes[0]);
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
    let [first, second] = solids(&read)[..] else {
        panic!("{read:?}");
    };
    assert_eq!((first.0, first.1), (metric, "Metric"));
    close(first.2, 1000.0);
    assert_eq!((second.0, second.1), (inch, "Imperial"));
    close(second.2, 25.4 * 25.4 * 25.4);
}

#[test]
fn a_part_in_inches_is_placed_in_millimetres_by_frames_each_in_its_own_units() {
    // A cube of 1 in, from 1 in along its x to 100 along its assembly's: its centre is half an
    // inch short of that, and half an inch up and along. By its use, and by a mapped item; by
    // frames, and by an operator, which is in the units of what it places the cube in, and
    // places it from its own origin, so half an inch past. And in an assembly in inches, 2 in
    // along that one's y, that's placed so itself.
    let half = 12.7;
    let (inches, millimetres) = (Length::Converted("INCH", 25.4), Length::Metre(".MILLI."));
    let (z, x) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    for way in 0..4 {
        let mut file = StepText::in_units(inches, Angle::Radian);
        let block = file.block([0.0; 3], [1.0; 3]);
        let from = if way == 2 { 0.0 } else { 1.0 };
        let from = file.placement([from, 0.0, 0.0], z, x);
        let mut part = file.part("Inch", &[block]);
        if way == 3 {
            let pair = file.part("Inches", &[]);
            let up = file.placement([0.0, 2.0, 0.0], z, x);
            file.place(pair, part, up);
            part = pair;
        }
        file.set_units(millimetres, Angle::Radian);
        let to = file.placement([100.0, 0.0, 0.0], z, x);
        let mut want = [100.0 - half, half, half];
        match way {
            1 | 2 => {
                let to = if way == 1 {
                    to
                } else {
                    want[0] = 100.0 + half;
                    file.operator([100.0, 0.0, 0.0], 1.0, [None; 3])
                };
                let map = file.add(format!("REPRESENTATION_MAP(#{from},#{})", part.shape));
                let item = file.add(format!("MAPPED_ITEM('',#{map},#{to})"));
                file.part("Mapped", &[item]);
            }
            _ => {
                let by = file.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{to})"));
                let root = file.part("Root", &[]);
                file.place_by(root, part, by);
            }
        }
        if way == 3 {
            want[1] += 50.8;
        }
        let read = read(file.bytes());
        // Where it's mapped, its own part is one nothing uses too, and stands by itself.
        let mut centers: Vec<[f64; 3]> = solids(&read).iter().map(|solid| solid.3).collect();
        centers.retain(|center| (center[0] - half).abs() > 1e-9);
        assert_eq!(
            (centers.len(), read.left_out.total),
            (1, 0),
            "{way}: {read:?}"
        );
        close_point(centers[0], want);
    }
}

#[test]
fn several_solids_of_one_product_come_in_the_files_order() {
    let mut file = StepText::new();
    // Not in order of size, so an order by anything but the file's would show.
    let sizes = [20.0, 10.0, 30.0];
    let stated: Vec<u32> = sizes
        .iter()
        .zip([0.0, 100.0, 200.0])
        .map(|(&size, x)| file.block([x, 0.0, 0.0], [size; 3]))
        .collect();
    file.part("Cubes", &stated);
    let read = read(file.bytes());
    let came = solids(&read);
    assert_eq!(came.len(), 3);
    for (((entity, product, volume, _), stated), size) in came.into_iter().zip(stated).zip(sizes) {
        assert_eq!((entity, product), (stated, "Cubes"));
        close(volume, size * size * size);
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
    assert_eq!((read.loose, read.left_out.total), (NOTHING, 0));
    // One shape, in its part's own frame, and two places.
    assert_eq!(read.shapes.len(), 1);
    close_point(sound(&read.shapes[0]).summary.center, [5.0, 10.0, 15.0]);
    let came = solids(&read);
    assert_eq!(came.len(), 2);
    for ((entity, product, volume, center), want) in came
        .into_iter()
        .zip([[105.0, 10.0, 15.0], [-10.0, 505.0, 15.0]])
    {
        assert_eq!((entity, product), (block, "Block"));
        close(volume, 6000.0);
        close_point(center, want);
    }
}

#[test]
fn a_part_turned_in_an_assembly_thats_turned_in_another_is_where_both_put_it() {
    // The block's centre (5, 10, 15), turned a quarter about z and moved 500 along y, is at
    // (−10, 505, 15); that turned a quarter about x, y to z and z to −y, and moved 1000 along
    // x, at (990, −15, 505). The other way round it would be elsewhere.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0, 20.0, 30.0]);
    let part = file.part("Block", &[block]);
    let inner = file.part("Inner", &[]);
    let root = file.part("Root", &[]);
    let to = file.placement([0.0, 500.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    file.place(inner, part, to);
    let to = file.placement([1000.0, 0.0, 0.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]);
    file.place(root, inner, to);
    let read = read(file.bytes());
    let [(entity, _, volume, center)] = solids(&read)[..] else {
        panic!("{read:?}");
    };
    assert_eq!(entity, block);
    close(volume, 6000.0);
    close_point(center, [990.0, -15.0, 505.0]);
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
    assert_eq!(read.shapes.len(), 1);
    let mut centers: Vec<[f64; 3]> = solids(&read)
        .into_iter()
        .map(|(_, product, _, center)| {
            assert_eq!(product, "Cube");
            center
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
    let [(entity, product, volume, center)] = solids(&read)[..] else {
        panic!("{read:?}");
    };
    assert_eq!((entity, product), (block, "Mapped"));
    close(volume, 6000.0);
    close_point(center, [105.0, 10.0, 15.0]);
}

#[test]
fn a_products_name_is_found_through_what_ties_its_shape_to_the_solid() {
    // Its shape is a plain representation, tied to another that holds the solid, as many
    // systems write one, either way round.
    for solid_first in [true, false] {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let holds = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
        let plain = file.representation("SHAPE_REPRESENTATION", &[]);
        file.product("Tied", plain);
        let (one, other) = if solid_first {
            (holds, plain)
        } else {
            (plain, holds)
        };
        file.tie("SHAPE_REPRESENTATION_RELATIONSHIP", one, other);
        let read = read(file.bytes());
        let [(entity, product, volume, _)] = solids(&read)[..] else {
            panic!("{read:?}");
        };
        assert_eq!((entity, product), (block, "Tied"));
        close(volume, 1000.0);
    }
}

#[test]
fn a_product_with_no_name_is_called_by_its_id_and_its_name_is_read_as_its_file_encodes_it() {
    for (id, name, called) in [
        ("P-100", "Bracket", "Bracket"),
        ("P-100", "", "P-100"),
        ("P-100", "  ", "P-100"),
        ("", "", ""),
    ] {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
        file.product_called(id, name, shape);
        let read = read(file.bytes());
        assert_eq!(read.shapes[0].product, called, "{id:?} {name:?}");
    }
    // `Klötzchen` in UTF-8, in STEP's own encoding, and in Latin-1, whose ö is the byte f6.
    let named = |name: &[u8]| {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        file.part("NAME-HERE", &[block]);
        let bytes = file.bytes();
        let mark = b"'NAME-HERE'";
        let at = bytes
            .windows(mark.len())
            .position(|window| window == mark)
            .unwrap();
        let bytes = [&bytes[..=at], name, &bytes[at + mark.len() - 1..]].concat();
        read(bytes).shapes[0].product.clone()
    };
    assert_eq!(named("Klötzchen".as_bytes()), "Klötzchen");
    assert_eq!(named(br"Kl\X2\00F6\X0\tzchen"), "Klötzchen");
    assert_eq!(named(b"Kl\xf6tzchen"), "Klötzchen");
}

#[test]
fn a_drawing_tied_to_a_parts_shape_doesnt_bring_its_solid_twice() {
    // AP242's draughting model of a part, which OCCT reads with the part's own shape.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0, 20.0, 30.0]);
    let part = file.part("Block", &[block]);
    let drawing = file.representation("DRAUGHTING_MODEL", &[block]);
    file.tie(
        "MECHANICAL_DESIGN_AND_DRAUGHTING_RELATIONSHIP",
        drawing,
        part.shape,
    );
    let read = read(file.bytes());
    let [(entity, _, volume, _)] = solids(&read)[..] else {
        panic!("{read:?}");
    };
    assert_eq!(entity, block);
    close(volume, 6000.0);
    assert_eq!(read.left_out.total, 0);
}

#[test]
fn a_cones_angle_is_read_in_the_files_unit() {
    // A frustum of radii 10 and 5, 5 high (its side at 45°): π·5/3·(100 + 50 + 25).
    for (angle, half) in [(Angle::Radian, PI / 4.0), (Angle::Degree, 45.0)] {
        let mut file = StepText::in_units(Length::Metre(".MILLI."), angle);
        let cone = file.frustum(10.0, 5.0, half);
        file.part("Cone", &[cone]);
        let read = read(file.bytes());
        let solid = sound(&read.shapes[0]);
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
        assert_eq!(read.shapes[0].product, "Klötzchen");
        close(sound(&read.shapes[0]).summary.volume, volume);
    }
    // Two parts are an assembly of two products, in their order.
    let both = read(exported(&[(&pin, "Pin"), (&plate, "Plate")]));
    let names: Vec<&str> = solids(&both).iter().map(|solid| solid.1).collect();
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
    let came: Vec<&StepShape> = read.placed().map(|(_, shape)| shape).collect();
    let entities: Vec<u32> = came.iter().map(|shape| shape.entity).collect();
    assert_eq!(entities, stated, "{read:?}");
    close(sound(came[0]).summary.volume, 1000.0);
    close(sound(came[2]).summary.volume, 27000.0);
    assert_eq!((read.loose, read.left_out.total), (NOTHING, 0));
    &came[1].came
}

#[test]
fn a_solid_with_a_face_missing_fails_alone_and_the_next_keeps_its_number() {
    let (file, stated) = cubes(|file, mut faces| {
        faces.pop();
        file.solid(&faces)
    });
    let read = read(file);
    let came = between(&read, stated);
    // Healing makes no solid of an open shell.
    let one_shell = ShapeCounts {
        solids: 0,
        loose: LooseShapes {
            shells: 1,
            ..NOTHING
        },
    };
    assert_eq!(came, &StepCame::Otherwise(one_shell));
}

#[test]
fn a_solid_of_no_faces_isnt_closed_and_the_next_keeps_its_number() {
    let (file, stated) = cubes(|file, _| file.faceless());
    let read = read(file);
    let came = between(&read, stated);
    assert_eq!(came, &StepCame::Faulty(SolidFault::Open));
}

#[test]
fn a_solid_that_isnt_sound_says_why_and_the_next_keeps_its_number() {
    // Another solid between two cubes, and the fault it came with.
    let fault = |made: &dyn Fn(&mut StepText) -> u32| {
        let (file, stated) = cubes(|file, _| made(file));
        let read = read(file);
        match between(&read, stated) {
            StepCame::Faulty(fault) => fault.clone(),
            other => panic!("{other:?}"),
        }
    };
    let volume = |made: &dyn Fn(&mut StepText) -> u32| match fault(made) {
        SolidFault::Volume { volume, .. } => volume,
        other => panic!("{other:?}"),
    };
    // A void across the wall of the block it's in.
    let across = fault(&|file| file.hollow([[0.0; 3], [10.0; 3]], [[8.0; 3], [5.0; 3]]));
    assert_eq!(across, SolidFault::Invalid);
    // A prism 10 high whose ends are bowties: its corners' shoelace is (−100 + 30) / 2 = −35.
    let bowtie = [[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 3.0]];
    close(volume(&|file| file.prism(&bowtie, 10.0)), -350.0);
    // Two cubes in one shell, each through the other, which OCCT makes a "valid" solid of,
    // one of them inside out: 1000 − 1000.
    let both = volume(&|file| {
        let faces: Vec<u32> = [[0.0; 3], [5.0; 3]]
            .into_iter()
            .flat_map(|at| {
                let (corners, faces) = box_of(at, [10.0; 3]);
                file.faces(&corners, &faces)
            })
            .collect();
        file.solid(&faces)
    });
    assert!(both.abs() < 1e-9, "{both}");
    // A plate thinner than the least two points may be apart by.
    volume(&|file| file.block([0.0; 3], [10.0, 10.0, 0.9e-7]));
    // A cube's corner 1.5 mm up its edge from where its faces meet.
    let moved = fault(&|file| {
        let cube = file.block([50.0, 0.0, 0.0], [10.0; 3]);
        let corner = file
            .of_kind("VERTEX_POINT")
            .into_iter()
            .find(|&id| {
                let at = &file.entity(id)["VERTEX_POINT('',#".len()..];
                let at = at.trim_end_matches(')').parse().unwrap();
                file.entity(at) == "CARTESIAN_POINT('',(60.0,10.0,10.0))"
            })
            .unwrap();
        let at = file.point([60.0, 10.0, 11.5]);
        file.replace(corner, format!("VERTEX_POINT('',#{at})"));
        cube
    });
    let SolidFault::Tolerance { tolerance } = moved else {
        panic!("{moved:?}");
    };
    assert!((tolerance - 1.5).abs() < 1e-5, "{tolerance}");
}

#[test]
fn a_solid_healing_leaves_on_the_edge_of_its_tolerances_is_sent_valid() {
    // Healing gives an edge the tolerance its curves are apart by, and reading its B-rep back
    // turns their directions by a last digit, which 2.5 km along a line is past it.
    let mut file = StepText::in_units(Length::Converted("INCH", 25.4), Angle::Radian);
    let sector = file.far_lined_sector();
    file.part("Sector", &[sector]);
    let read = read(file.bytes());
    let solid = sound(&read.shapes[0]);
    // An eighth of a frustum, π/8 · h/3 · (r² + r·s + s²), in inches.
    let (r, s, h) = (0.466572934888, 0.469631760025, 0.5 - 0.412406708556);
    let inches = PI / 24.0 * h * (r * r + r * s + s * s);
    close(solid.summary.volume, inches * 25.4 * 25.4 * 25.4);
    // As the kernel reads it, and as it reads what it writes of it.
    let sent = silico_kernel::from_brep(solid.shape.brep().as_bytes()).unwrap();
    let again = silico_kernel::from_brep(&silico_kernel::to_brep(&sent).unwrap()).unwrap();
    assert_eq!((sent.is_valid(), again.is_valid()), (Ok(true), Ok(true)));
}

#[test]
fn a_solid_that_fails_fails_at_every_place_its_assembly_puts_it() {
    // A part of a sound cube and a solid of no faces, placed twice: four numbers.
    let mut file = StepText::new();
    let good = file.block([0.0; 3], [10.0; 3]);
    let bad = file.faceless();
    let part = file.part("Part", &[bad, good]);
    let root = file.part("Root", &[]);
    for x in [0.0, 100.0] {
        let to = file.placement([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        file.place(root, part, to);
    }
    let read = read(file.bytes());
    let came: Vec<(u32, bool)> = read
        .placed()
        .map(|(_, shape)| (shape.entity, matches!(shape.came, StepCame::Solid(_))))
        .collect();
    assert_eq!(
        came,
        [(bad, false), (good, true), (bad, false), (good, true)]
    );
    // Where each would stand is known, though it came with no face.
    for (n, center) in [
        (0, [5.0; 3]),
        (1, [5.0; 3]),
        (2, [105.0, 5.0, 5.0]),
        (3, [105.0, 5.0, 5.0]),
    ] {
        close_point(there(read.solids[n].place, [5.0; 3]), center);
    }
    assert_eq!((read.loose, read.left_out.total), (NOTHING, 0));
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
    let far: Vec<Option<f64>> = read.solids.iter().map(|solid| solid.far).collect();
    let [None, Some(far), None] = far[..] else {
        panic!("{far:?}");
    };
    close(far, 1_000_010.0);
    // Its shape is sound all the same: it's where it stands that isn't.
    for (shape, volume) in read.shapes.iter().zip([1e9, 1e3, 1e9]) {
        close(sound(shape).summary.volume, volume);
    }
}

#[test]
fn a_part_is_too_far_where_its_assembly_puts_it_and_nowhere_else() {
    // A cone's frustum, its foot a circle of radius 10 about the origin, placed near; past a
    // kilometre; and turned 45° about z with its foot a hair inside one, where the corners of
    // its box, 10·√2 out, would be past.
    let mut file = StepText::new();
    let cone = file.frustum(10.0, 5.0, PI / 4.0);
    let cone = file.part("Cone", &[cone]);
    let root = file.part("Root", &[]);
    let (up, turned) = ([0.0, 0.0, 1.0], [1.0, 1.0, 0.0]);
    for (x, along) in [
        (0.0, [1.0, 0.0, 0.0]),
        (1e6, [1.0, 0.0, 0.0]),
        (1e6 - 10.001, turned),
        (-(1e6 - 9.0), turned),
    ] {
        let to = file.placement([x, 0.0, 0.0], up, along);
        file.place(root, cone, to);
    }
    let read = read(file.bytes());
    assert_eq!(read.shapes.len(), 1);
    let far: Vec<Option<f64>> = read.solids.iter().map(|solid| solid.far).collect();
    let [None, Some(past), None, Some(below)] = far[..] else {
        panic!("{far:?}");
    };
    close(past, 1_000_010.0);
    close(below, 1_000_001.0);
}

#[test]
fn what_isnt_a_solid_is_counted_and_left_out() {
    // Beside a cube: a box's five faces in a surface model, and a set of two lines and three
    // points. Each kind has a count of its own, so none is taken for another.
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [10.0; 3]);
    file.part("Cube", &[cube]);
    let (corners, faces) = box_of([100.0, 0.0, 0.0], [20.0; 3]);
    let mut faces = file.faces(&corners, &faces);
    faces.pop();
    let faces: Vec<String> = faces.iter().map(|face| format!("#{face}")).collect();
    let shell = file.add(format!("OPEN_SHELL('',({}))", faces.join(",")));
    let surfaces = file.add(format!("SHELL_BASED_SURFACE_MODEL('',(#{shell}))"));
    let shape = file.representation("MANIFOLD_SURFACE_SHAPE_REPRESENTATION", &[surfaces]);
    file.product("Shell", shape);
    let mut set = Vec::new();
    for y in [0.0, 10.0] {
        let (from, to) = ([200.0, y, 0.0], [210.0, y, 0.0]);
        let line = file.line(from, to);
        let (from, to) = (file.point(from), file.point(to));
        set.push(file.add(format!(
            "TRIMMED_CURVE('',#{line},(#{from}),(#{to}),.T.,.CARTESIAN.)"
        )));
    }
    for x in [300.0, 310.0, 320.0] {
        set.push(file.point([x, 0.0, 0.0]));
    }
    let set: Vec<String> = set.iter().map(|one| format!("#{one}")).collect();
    let set = file.add(format!("GEOMETRIC_CURVE_SET('',({}))", set.join(",")));
    let shape = file.representation(
        "GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION",
        &[set],
    );
    file.product("Wires", shape);
    let read = read(file.bytes());
    let [(entity, _, volume, _)] = solids(&read)[..] else {
        panic!("{read:?}");
    };
    assert_eq!(entity, cube);
    close(volume, 1000.0);
    assert_eq!(
        read.loose,
        LooseShapes {
            shells: 1,
            edges: 2,
            vertices: 3,
            ..NOTHING
        }
    );
}

/// A 10 mm cube's corners, and its faces as twelve triangles.
fn cube_in_triangles() -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let (corners, faces) = box_of([0.0; 3], [10.0; 3]);
    let triangles = faces
        .iter()
        .flat_map(|face| [[face[0], face[1], face[2]], [face[0], face[2], face[3]]])
        .collect();
    (corners, triangles)
}

#[test]
fn a_solid_of_triangles_is_counted_and_never_a_solid() {
    let (corners, triangles) = cube_in_triangles();
    // Alone, and beside the B-rep it's a mesh of, which comes in as itself.
    let mut alone = StepText::new();
    let mesh = alone.triangles(&corners, &triangles, None);
    let shape = alone.representation("TESSELLATED_SHAPE_REPRESENTATION", &[mesh]);
    alone.product("Mesh", shape);
    let came = read(alone.bytes());
    assert_eq!((came.solids, came.triangulated), (vec![], 1));

    let mut both = StepText::new();
    let block = both.block([0.0; 3], [10.0; 3]);
    let part = both.part("Block", &[block]);
    let mesh = both.triangles(&corners, &triangles, Some(block));
    let shape = both.representation("TESSELLATED_SHAPE_REPRESENTATION", &[mesh]);
    both.tie("SHAPE_REPRESENTATION_RELATIONSHIP", part.shape, shape);
    let came = read(both.bytes());
    let [(entity, _, volume, _)] = solids(&came)[..] else {
        panic!("{came:?}");
    };
    assert_eq!(entity, block);
    close(volume, 1000.0);
    assert_eq!((came.triangulated, came.left_out.total), (1, 0));

    // Set elsewhere, as AP242 writes one, of several kinds at once, which OCCT doesn't know.
    let mut moved = StepText::new();
    let mesh = moved.triangles(&corners, &triangles, None);
    let face = moved.of_kind("TRIANGULATED_FACE")[0];
    let to = moved.placement([5.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    moved.replace(
        mesh,
        format!(
            "( GEOMETRIC_REPRESENTATION_ITEM() REPOSITIONED_TESSELLATED_ITEM(#{to}) \
             REPRESENTATION_ITEM('') TESSELLATED_ITEM() TESSELLATED_SOLID((#{face}),$) )"
        ),
    );
    let shape = moved.representation("TESSELLATED_SHAPE_REPRESENTATION", &[mesh]);
    moved.product("Mesh", shape);
    let came = read(moved.bytes());
    assert_eq!((came.solids, came.triangulated), (vec![], 1));
    assert_eq!((came.left_out.total, came.unknown.total), (0, 0));
}

#[test]
fn a_solid_the_file_never_places_is_named() {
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
    let nowhere = file.use_unplaced(root, used);
    let read = read(file.bytes());
    let entities: Vec<u32> = solids(&read).iter().map(|solid| solid.0).collect();
    assert_eq!(entities, [placed], "{read:?}");
    // The solid no part has, and the use that doesn't say where.
    assert_eq!(read.left_out.first, [lost, nowhere]);
}

#[test]
fn a_part_placed_once_and_used_once_more_without_a_place_comes_once_and_is_named() {
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [10.0; 3]);
    let part = file.part("Cube", &[cube]);
    let root = file.part("Root", &[]);
    let to = file.placement([100.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    file.place(root, part, to);
    let nowhere = file.use_unplaced(root, part);
    let read = read(file.bytes());
    let [(_, _, _, center)] = solids(&read)[..] else {
        panic!("{read:?}");
    };
    close_point(center, [105.0, 5.0, 5.0]);
    assert_eq!(read.left_out.first, [nowhere]);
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
    assert_eq!((&read.shapes[..], &read.solids[..]), (&[][..], &[][..]));
    assert_eq!(
        read.loose,
        LooseShapes {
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
    // Killed before the file was sent, or while it was read.
    assert!(
        matches!(
            stopped.code(),
            ErrorCode::WorkerCrashed | ErrorCode::WorkerUnavailable
        ),
        "{stopped:?}"
    );
}
