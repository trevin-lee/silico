//! break-it: the mesh worker on solids with poles, tips, and seams, far from the origin or a
//! hundredth of a millimetre across, at sizes far from any a study would set, and on bytes that
//! aren't a solid. Each mesh is measured by hand, and no refusal is a crash or a hang.

use std::f64::consts::PI;
use std::path::Path;

use super::brep_fixture::{fixture, with_crc};
use super::close::assert_close;
use super::cube_elements::cube;
use super::exported::data;
use super::geometry::{cone, cut, cylinder, moved, torus};
use super::kernel::mesher;
use super::meshing::{STUDY, assert_on_their_own, checked, made, pieces, sizes, volume};
use super::wait::WAIT;

use silico_core::ErrorCode;
use silico_core::mesh_worker::{Mesher as _, NoMesh};
use silico_core::simulation::{Sizes, Unsound};
use silico_core::worker::{Worker, WorkerKind};
use silico_kernel::{CopiesOp, Primitive, Shape, copies, describe_whole, make, make_box};
use silico_protocol::{Blob, EdgeCurve, Generation, MeshSolid, Op, Placement, Reply, ShapeData};

/// `shape` meshed to `sizes`: every node on its own face or edge, and the volume `by_hand` to
/// `within` of it.
fn assert_meshed(what: &str, shape: &Shape, sizes: Sizes, by_hand: f64, within: f64) {
    let made = made(shape, sizes).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    assert_on_their_own(what, shape, &made, 7);
    let sound = checked(shape, made).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    assert_close(what, volume(sound.mesh()), by_hand, within);
}

#[test]
fn poles_and_tips_are_meshed_and_an_edge_that_is_a_point_has_no_piece() {
    let sphere = make(&Primitive::Sphere { radius: 5.0 }).unwrap();
    let cone = cone(5.0, 0.0, 12.0);
    for (what, shape, by_hand, points) in [
        ("a sphere", sphere, 500.0 / 3.0 * PI, 2),
        ("a cone", cone, 100.0 * PI, 1),
    ] {
        assert_meshed(what, &shape, sizes(2.0, 0.4), by_hand, 2e-3);
        let edges = describe_whole(&shape).unwrap().edges;
        let point = |edge: &u32| edges[*edge as usize - 1].curve == EdgeCurve::Degenerated;
        assert_eq!((1..=edges.len() as u32).filter(point).count(), points);
        let made = made(&shape, sizes(2.0, 0.4)).unwrap();
        let having = pieces(&checked(&shape, made).unwrap());
        assert!(!having.keys().any(point), "{what}: {having:?}");
        assert_eq!(having.len(), edges.len() - points, "{what}");
    }
}

#[test]
fn a_solid_far_away_or_very_small_is_meshed_as_any_other() {
    let far = moved(&cube(10.0), [500_000.0, -400_000.0, 300_000.0]);
    // A double there has 6e-11 mm between it and the next.
    assert_meshed("far away", &far, sizes(3.0, 0.6), 1000.0, 1e-9);
    let small = cube(0.01);
    assert_meshed("small", &small, sizes(0.003, 0.0006), 1e-6, 1e-9);
    // A sheet a thousand times as wide as it's thick.
    let sheet = make_box(100.0, 100.0, 0.1).unwrap();
    assert_meshed("a sheet", &sheet, sizes(10.0, 2.0), 1000.0, 1e-9);
}

#[test]
fn sizes_far_from_the_solids_own_still_fill_it() {
    let cylinder = cylinder(5.0, 20.0);
    let whole = 500.0 * PI;
    let usual = sizes(4.0, 0.8);
    for (what, sizes, within) in [
        ("a kilometre, and no less", sizes(1e6, 1e6), 0.05),
        (
            "a kilometre, and as small as it likes",
            sizes(1e6, 1e-6),
            1e-3,
        ),
        (
            "three a turn",
            Sizes {
                per_turn: 3,
                ..usual
            },
            0.05,
        ),
        (
            "four billion a turn, down to the least",
            Sizes {
                per_turn: u32::MAX,
                ..usual
            },
            1e-4,
        ),
        (
            "no growth",
            Sizes {
                growth: f64::MIN_POSITIVE,
                ..usual
            },
            1e-3,
        ),
        (
            "all the growth there is",
            Sizes {
                growth: f64::MAX,
                ..usual
            },
            1e-3,
        ),
    ] {
        assert_meshed(what, &cylinder, sizes, whole, within);
    }
}

#[test]
fn two_whole_tori_in_one_solid_are_each_meshed_as_their_own_face() {
    // A block 40 × 40 × 20 with two rings hollowed out of its middle, one inside the other:
    // r 3 round r 10, and r 1 round r 4. 2π²Rr² of each is gone.
    let mut block = make_box(40.0, 40.0, 20.0).unwrap();
    for (major_radius, minor_radius) in [(10.0, 3.0), (4.0, 1.0)] {
        let ring = torus(major_radius, minor_radius);
        block = cut(&block, &moved(&ring, [20.0, 20.0, 10.0]));
    }
    let by_hand = 32_000.0 - 188.0 * PI * PI;
    assert_meshed("two rings", &block, sizes(5.0, 1.0), by_hand, 1e-4);
}

#[test]
fn a_sharp_point_is_meshed_wherever_it_is_however_small_and_in_a_mirror() {
    // A cone r 5 and 12 high, 100π, at a size its wall can't be meshed at as it is.
    let cone = |scale: f64| cone(5.0 * scale, 0.0, 12.0 * scale);
    let far = moved(&cone(1.0), [500_000.0, -400_000.0, 300_000.0]);
    let by_hand = 100.0 * PI;
    assert_meshed("far", &far, sizes(1.36, 0.272), by_hand, 2e-3);
    let small = sizes(0.001_36, 0.000_272);
    assert_meshed("small", &cone(1e-3), small, by_hand * 1e-9, 2e-3);
    // A block with it hollowed out twice, once as a mirror has it, its wall's own coordinates
    // left-handed.
    let block = make_box(40.0, 20.0, 20.0).unwrap();
    let tool = moved(&cone(1.0), [10.0, 10.0, 4.0]);
    let mirror = Placement::Mirror {
        origin: [20.0, 0.0, 0.0],
        normal: [1.0, 0.0, 0.0],
    };
    let twice = copies(CopiesOp::Cut, &block, &tool, &[mirror], true).unwrap();
    let left = 16_000.0 - 2.0 * by_hand;
    assert_meshed("mirrored", &twice.shape, sizes(4.0, 0.8), left, 2e-3);
}

#[test]
fn bytes_that_are_no_solid_are_refused_and_the_worker_goes_on() {
    let exe = Path::new(env!("CARGO_BIN_EXE_silico-mesh-worker"));
    let mut worker = Worker::spawn_as(exe, WorkerKind::Mesh).unwrap();
    let mut ask = |brep: Vec<u8>| {
        let request = MeshSolid {
            shape: ShapeData::unchecked(Blob::inline(brep)),
            size: 5.0,
            least: 1.0,
            per_turn: 12,
            growth: 0.3,
        };
        worker.call(Generation(1), Op::MeshSolid(Box::new(request)), WAIT)
    };
    let whole = data(&cube(10.0)).brep().as_bytes().to_vec();
    let half = whole[..whole.len() / 2].to_vec();
    let (not_whole, not_read) = (ErrorCode::InvalidInput, ErrorCode::KernelFailed);
    for (what, brep, code) in [
        ("nothing", vec![], not_whole),
        ("three bytes", vec![0; 3], not_whole),
        // The bytes given are all there, and OCCT's reader is what fails.
        ("a checksum alone", with_crc(vec![]), not_read),
        ("words", with_crc(b"not a solid at all".to_vec()), not_read),
        ("half a cube", with_crc(half), not_read),
    ] {
        let error = ask(brep).unwrap_err();
        assert_eq!(error.code(), code, "{what}: {error}");
    }
    assert!(matches!(ask(whole), Ok(Reply::SolidMeshed(_))));
}

#[test]
fn a_solid_with_a_face_that_bounds_nothing_is_meshed_whole_or_refused() {
    // A 10 × 20 × 30 box whose face at x = 0 its shell holds as inside it, or outside (the
    // fixtures' README), so its skin has five faces and a sixth in the gap. Gmsh takes the one
    // outside for a face like any other, and leaves out the one inside.
    let made = |name| {
        let shape = silico_kernel::from_brep(&fixture(name)).unwrap();
        let made = mesher().mesh(&data(&shape), sizes(5.0, 1.0), STUDY, &|_| ());
        made.and_then(|made| checked(&shape, made))
    };
    let whole = made("box_external_face1.bin").unwrap();
    assert_close("outside", volume(whole.mesh()), 6000.0, 1e-9);
    let open = Unsound {
        cause: "the mesher couldn't mesh it, and didn't say why".to_owned(),
        faces: vec![],
    };
    assert_eq!(
        made("box_internal_face1.bin").unwrap_err(),
        NoMesh::Unsound(open)
    );
}
