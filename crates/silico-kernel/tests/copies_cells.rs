//! The copies boolean's cells (docs/ports/boolean-cells.md) on the real kernel: the pieces
//! OCCT splits a copies step's inputs into, each given as the inputs that hold it, which
//! the core reads to say which copy cuts or adds. Each set of holders worked out by hand
//! from where the shapes lie, each volume by hand.

use super::close::assert_close;
use super::kernel::kernel;
use silico_core::kernel::{
    BooleanOp, BuiltData, CopiesOp, KernelWorker, Placement, Primitive, ShapeData,
};
use std::f64::consts::PI;

/// The 40 × 40 × 10 plate centred on the z axis, its top at z = 0.
const PLATE: f64 = 16000.0;

fn at(k: &mut KernelWorker, primitive: Primitive, offset: [f64; 3]) -> ShapeData {
    let made = k.make(primitive).unwrap();
    k.translate(&made, offset).unwrap().shape
}

fn plate(k: &mut KernelWorker) -> ShapeData {
    let block = Primitive::Box {
        dx: 40.0,
        dy: 40.0,
        dz: 10.0,
    };
    at(k, block, [-20.0, -20.0, -10.0])
}

/// A cube of side `s` with its least corner at `corner`.
fn cube(k: &mut KernelWorker, corner: [f64; 3], s: f64) -> ShapeData {
    let block = Primitive::Box {
        dx: s,
        dy: s,
        dz: s,
    };
    at(k, block, corner)
}

fn moved(x: f64, y: f64) -> Placement {
    Placement::Translation {
        offset: [x, y, 0.0],
    }
}

/// `tool` where it is and at each of `placements`, fused into or cut from `base`, and the
/// volume the result gained (negative: lost).
fn with_tool(
    k: &mut KernelWorker,
    op: CopiesOp,
    base: &ShapeData,
    tool: &ShapeData,
    placements: &[Placement],
) -> (BuiltData, f64) {
    let built = k.copies(op, base, tool, placements, true).unwrap();
    let change = k.summarize(&built.shape).unwrap().volume - k.summarize(base).unwrap().volume;
    (built, change)
}

fn cells(built: &BuiltData) -> Vec<Vec<u32>> {
    built.history.cells.clone()
}

#[test]
fn each_piece_of_the_base_is_held_by_the_copies_it_lies_in() {
    let mut k = kernel();
    let base = plate(&mut k);
    // A 4 mm cube half in the plate's top (z −2 to 2), the tool (input 1), and a copy 2
    // along x (input 2), half over it: in the plate, x 0 to 2 the tool's alone, 2 to 4 both,
    // 4 to 6 the copy's; above it the same three pieces, the base's none; and the rest of
    // the plate, the base's alone. 6 × 4 × 2 removed.
    let pocket = cube(&mut k, [0.0, 0.0, -2.0], 4.0);
    let (built, change) = with_tool(&mut k, CopiesOp::Cut, &base, &pocket, &[moved(2.0, 0.0)]);
    assert_eq!(
        cells(&built),
        [
            vec![0],
            vec![0, 1],
            vec![0, 1, 2],
            vec![0, 2],
            vec![1],
            vec![1, 2],
            vec![2]
        ]
    );
    assert_close("half over", change, -48.0, 1e-9);
    // Two copies exactly on each other at x 5, without the tool: every piece of one is the
    // other's too, in the plate and above it. One pocket, 4 × 4 × 2.
    let built = k
        .copies(
            CopiesOp::Cut,
            &base,
            &pocket,
            &[moved(5.0, 0.0), moved(5.0, 0.0)],
            false,
        )
        .unwrap();
    assert_eq!(cells(&built), [vec![0], vec![0, 1, 2], vec![1, 2]]);
    assert_close(
        "landed",
        k.summarize(&built.shape).unwrap().volume,
        PLATE - 32.0,
        1e-9,
    );
    // Flush with the plate's side, x 16 to 20, and a copy 5 along y: each holds its pocket
    // of the plate and its part above, the side face shared, not split. 2 × 4 × 4 × 2.
    let flush = cube(&mut k, [16.0, 0.0, -2.0], 4.0);
    let (built, change) = with_tool(&mut k, CopiesOp::Cut, &base, &flush, &[moved(0.0, 5.0)]);
    assert_eq!(
        cells(&built),
        [vec![0], vec![0, 1], vec![0, 2], vec![1], vec![2]]
    );
    assert_close("flush", change, -64.0, 1e-9);
}

#[test]
fn a_copy_meeting_the_base_on_a_face_or_inside_it_or_not_at_all_holds_what_it_should() {
    let mut k = kernel();
    let base = plate(&mut k);
    // Resting on the top (z 0 to 4), and a copy 5 along: no face of either inside the
    // other, so no piece is shared. A cut removes nothing; a fuse adds both, 2 × 64.
    let resting = cube(&mut k, [0.0, 0.0, 0.0], 4.0);
    for (op, gained) in [(CopiesOp::Cut, 0.0), (CopiesOp::Fuse, 128.0)] {
        let (built, change) = with_tool(&mut k, op, &base, &resting, &[moved(5.0, 0.0)]);
        assert_eq!(cells(&built), [vec![0], vec![1], vec![2]], "{op:?}");
        assert!((change - gained).abs() < 1e-9 * PLATE, "{op:?}: {change}");
    }
    // Wholly inside the plate (z −7 to −5), meeting none of its faces, and a copy: the
    // plate is split by their faces, its inner pieces each the cube itself. A cut leaves
    // two voids, 2 × 8; a fuse adds nothing.
    let inside = cube(&mut k, [0.0, 0.0, -7.0], 2.0);
    for (op, gained) in [(CopiesOp::Cut, -16.0), (CopiesOp::Fuse, 0.0)] {
        let (built, change) = with_tool(&mut k, op, &base, &inside, &[moved(5.0, 0.0)]);
        assert_eq!(cells(&built), [vec![0], vec![0, 1], vec![0, 2]], "{op:?}");
        assert!((change - gained).abs() < 1e-9 * PLATE, "{op:?}: {change}");
    }
    // Above the plate, apart from it: each its own piece. A cut removes nothing.
    let above = cube(&mut k, [0.0, 0.0, 5.0], 2.0);
    let (built, change) = with_tool(&mut k, CopiesOp::Cut, &base, &above, &[moved(5.0, 0.0)]);
    assert_eq!(cells(&built), [vec![0], vec![1], vec![2]]);
    assert!(change.abs() < 1e-9 * PLATE, "{change}");
}

#[test]
fn copies_closer_than_the_fuzzy_value_share_their_pieces_and_one_further_off_has_its_own() {
    // The 4 mm pocket of the first test as the tool (input 1), and copies at x 5 (2),
    // 5.00001 (3), and 5.001 (4). The fuzzy value, 10 × 1e-7 × the diagonal of the box
    // round all of them (40 × 40 × 12, √3344), is 5.78e-5 (docs/ports/booleans.md): copy 3
    // lies within it of copy 2, so OCCT takes them for one and every piece of one is the
    // other's; copy 4, 1e-3 off, has a sliver of the plate (x 9 to 9.001) and of the air
    // above its own. Removed: the tool's 32, copy 2's 32, and the sliver's 0.001 × 4 × 2,
    // to within the fuzzy value times the area it can move, copy 4's faces in the plate,
    // 4 × 4 + 4 × 2 × 4.
    let mut k = kernel();
    let base = plate(&mut k);
    let pocket = cube(&mut k, [0.0, 0.0, -2.0], 4.0);
    let (built, change) = with_tool(
        &mut k,
        CopiesOp::Cut,
        &base,
        &pocket,
        &[moved(5.0, 0.0), moved(5.00001, 0.0), moved(5.001, 0.0)],
    );
    assert_eq!(
        cells(&built),
        [
            vec![0],
            vec![0, 1],
            vec![0, 2, 3],
            vec![0, 2, 3, 4],
            vec![0, 4],
            vec![1],
            vec![2, 3],
            vec![2, 3, 4],
            vec![4]
        ]
    );
    let fuzzy = 10.0 * 1e-7 * libm::sqrt(3344.0);
    let expected = -(64.0 + 0.001 * 4.0 * 2.0);
    assert!(
        (change - expected).abs() <= fuzzy * 48.0,
        "{change} against {expected}"
    );
}

#[test]
fn the_grids_centre_hole_alone_holds_its_core_and_the_bosses_centre_its_own() {
    // ⌀2 through holes 1.2 apart, 3 × 3, the plate holed at the origin first, the other 8
    // copies (inputs 1 to 8, at x, y = 1.2 · (0,1), (0,2), (1,0), (1,1), (1,2), (2,0),
    // (2,1), (2,2)): the centre, input 4, lies in no other's wall, but the piece of the
    // plate within 1 of its axis and further than 1 from its four neighbours' (0.172807 mm²
    // in section, docs/ports/boolean-cells.md) is its alone. The step removes the nine's
    // union, 178.896015 (silico-kernel's adversarial_hole_patterns), less the seed's 10π.
    let mut k = kernel();
    let plate = plate(&mut k);
    let pin = at(
        &mut k,
        Primitive::Cylinder {
            radius: 1.0,
            height: 20.0,
        },
        [0.0, 0.0, -15.0],
    );
    let holed = k.boolean(BooleanOp::Cut, &plate, &pin).unwrap().shape;
    let grid: Vec<Placement> = (0..3)
        .flat_map(|i| (0..3).map(move |j| (i, j)))
        .filter(|&ij| ij != (0, 0))
        .map(|(i, j)| moved(1.2 * f64::from(i), 1.2 * f64::from(j)))
        .collect();
    let built = k.copies(CopiesOp::Cut, &holed, &pin, &grid, false).unwrap();
    assert!(
        built.history.cells.contains(&vec![0, 4]),
        "{:?}",
        cells(&built)
    );
    let change = k.summarize(&built.shape).unwrap().volume - k.summarize(&holed).unwrap().volume;
    assert_close(
        "the grid",
        change,
        -(178.896_015_239_359_3 - 10.0 * PI),
        1e-9,
    );
    // Its fuse's mirror: ⌀2 bosses 3 tall on the plate (z −1 to 3), the seed fused first:
    // the centre's core above the plate is its alone, a piece no other input holds. The
    // nine's union above the plate, 17.889602 × 3, less the seed's 3π.
    let boss = at(
        &mut k,
        Primitive::Cylinder {
            radius: 1.0,
            height: 4.0,
        },
        [0.0, 0.0, -1.0],
    );
    let bossed = k.boolean(BooleanOp::Fuse, &plate, &boss).unwrap().shape;
    let built = k
        .copies(CopiesOp::Fuse, &bossed, &boss, &grid, false)
        .unwrap();
    assert!(
        built.history.cells.contains(&vec![4]),
        "{:?}",
        cells(&built)
    );
    let change = k.summarize(&built.shape).unwrap().volume - k.summarize(&bossed).unwrap().volume;
    assert_close(
        "the bosses",
        change,
        17.889_601_523_935_93 * 3.0 - 3.0 * PI,
        1e-9,
    );
}
