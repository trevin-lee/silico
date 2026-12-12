//! The kernel's draft (docs/ports/draft.md, §7.1; M6.15): faces of a solid tapered by an
//! angle about a neutral plane, on the real kernel. Every volume, centre, and place is worked
//! out by hand from where the drafted faces end up, as section 2 of the note works them;
//! FreeCAD's `TestDraft` is among them. The history is checked element by element against
//! where the geometry puts each one. Every refusal section 2 found comes back as data, none a
//! crash; and the same request gives the same bytes on any worker and through the pool.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_PI_2, PI};
use std::time::Duration;

use super::close::assert_close;
use super::face_where::face_where;
use super::kernel::kernel;
use silico_core::ErrorCode;
use silico_core::kernel::{
    DraftedData, ElementFate, Generation, KernelRequest, Primitive, ShapeData, Surface,
};
use silico_core::pool::{KernelPool, Outcome};
use silico_kernel::{
    BooleanOp, Drafted, KernelErrorKind, Shape, boolean, describe_whole, draft, fillet, make,
    summarize, to_brep, translate,
};
use silico_protocol::{DraftStatus, ElementKind, ElementRef, LooseElements, Operation, Refusal};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// The relative precision a summary's volume and area are integrated to.
const PRECISE: f64 = 1e-9;

/// How far a point worked out by hand may be from where OCCT puts it, in millimetres.
const NEAR: f64 = 1e-9;

pub const ORIGIN: [f64; 3] = [0.0, 0.0, 0.0];
pub const UP: [f64; 3] = [0.0, 0.0, 1.0];
pub const ALONG_X: [f64; 3] = [1.0, 0.0, 0.0];

pub fn radians(degrees: f64) -> f64 {
    degrees.to_radians()
}

pub fn t5() -> f64 {
    libm::tan(radians(5.0))
}

pub fn block(dx: f64, dy: f64, dz: f64) -> Shape {
    make(&Primitive::Box { dx, dy, dz }).unwrap()
}

pub fn cube(side: f64) -> Shape {
    block(side, side, side)
}

/// `faces` of `shape` drafted by `degrees` about the plane through `point` square to
/// `normal`, pulled along `normal`.
fn drafted(
    shape: &Shape,
    faces: &[u32],
    degrees: f64,
    point: [f64; 3],
    normal: [f64; 3],
) -> Drafted {
    draft(shape, faces, radians(degrees), point, normal, normal).unwrap()
}

fn refusal(
    shape: &Shape,
    faces: &[u32],
    degrees: f64,
    point: [f64; 3],
    normal: [f64; 3],
) -> Refusal {
    match draft(shape, faces, radians(degrees), point, normal, normal) {
        Ok(_) => panic!("{faces:?} at {degrees}° was built"),
        Err(e) => e.refusal().clone(),
    }
}

fn assert_near(what: &str, got: [f64; 3], want: [f64; 3]) {
    let off = (0..3).map(|i| (got[i] - want[i]).abs()).fold(0.0, f64::max);
    assert!(off <= NEAR, "{what}: got {got:?}, want {want:?}");
}

/// A valid result's volume, centre of mass, and face, edge, and vertex counts, one solid.
fn assert_solid(what: &str, made: &Drafted, volume: f64, centre: [f64; 3], counts: [u32; 3]) {
    let s = summarize(&made.built.shape).unwrap();
    assert!(s.valid, "{what}: the result isn't valid");
    assert_close(&format!("{what}: volume"), s.volume, volume, PRECISE);
    let off = (0..3)
        .map(|i| (s.center[i] - centre[i]).abs())
        .fold(0.0, f64::max);
    assert!(
        off <= 1e-7,
        "{what}: centre {:?}, by hand {centre:?}",
        s.center
    );
    assert_eq!([s.faces, s.edges, s.vertices], counts, "{what}: the counts");
    assert_eq!(made.built.history.result.solids, 1, "{what}: one solid");
}

/// The integral from `lo` to `hi` of the polynomial `poly` (coefficients from the constant).
pub fn integral(poly: &[f64], lo: f64, hi: f64) -> f64 {
    // Each term's powers by multiplication: `powi` isn't bit-identical across platforms.
    let (mut h, mut l, mut sum) = (hi, lo, 0.0);
    for (k, c) in (1u32..).zip(poly) {
        sum += c * (h - l) / f64::from(k);
        h *= hi;
        l *= lo;
    }
    sum
}

/// A 10 square section centred at (5, 5) whose sides lean in by `lean` per unit z above
/// z = `neutral`, from z = 0 to 10: its volume and the height of its centre.
fn square_frustum(lean: f64, neutral: f64) -> (f64, f64) {
    // Width w = a + b z; area w²; z-moment z w².
    let (a, b) = (10.0 + 2.0 * lean * neutral, -2.0 * lean);
    let area = [a * a, 2.0 * a * b, b * b];
    let moment = [0.0, a * a, 2.0 * a * b, b * b];
    let volume = integral(&area, 0.0, 10.0);
    (volume, integral(&moment, 0.0, 10.0) / volume)
}

/// The one image an input element's fate gives: kept, or modified into one.
fn image(fate: &ElementFate, kind: ElementKind) -> u32 {
    assert!(fate.generated.is_empty(), "{fate:?} generated something");
    match (fate.kept, fate.modified.as_slice()) {
        (Some(kept), []) => kept,
        (None, [one]) => {
            assert_eq!(one.element.kind, kind);
            one.element.index
        }
        _ => panic!("not one image: {fate:?}"),
    }
}

#[test]
fn a_10_cubes_sides_drafted_5_degrees_are_by_hand_about_any_plane_and_either_way() {
    // Section 2's A, A′, and B: the four sides lean in by tan 5° per unit z above the
    // neutral plane (A: z = 0, 835.228...), out with `reversed` (A′: 1,185.18...), and about
    // the top (B: the same solid as A′, turned upside down in z, so its centre is mirrored).
    let t = t5();
    let c = cube(10.0);
    for (what, degrees, neutral, note) in [
        ("A", 5.0, 0.0, 835.228_361_275_555_1),
        ("A′", -5.0, 0.0, 1_185.183_015_379_251_2),
        ("B", 5.0, 10.0, 1_185.183_015_379_251_2),
    ] {
        let lean = if degrees > 0.0 { t } else { -t };
        let (volume, cz) = square_frustum(lean, neutral);
        assert_close(&format!("{what}: the note's volume"), volume, note, 1e-12);
        let made = drafted(&c, &[1, 2, 3, 4], degrees, [0.0, 0.0, neutral], UP);
        assert_solid(what, &made, volume, [5.0, 5.0, cz], [6, 12, 8]);
        assert_eq!(made.drafted, [1, 2, 3, 4], "{what}: the four sides drafted");
    }
}

#[test]
fn the_history_keeps_every_element_where_the_geometry_puts_it() {
    // A: each face, edge, and vertex of the cube is its one image's, and that image lies
    // where the draft puts it: the bottom (on the neutral plane) where it was, the top inset
    // by 10 tan 5° on every side, each side a trapezoid leaning in.
    let t = t5();
    let input = cube(10.0);
    let before = describe_whole(&input).unwrap();
    let made = drafted(&input, &[1, 2, 3, 4], 5.0, ORIGIN, UP);
    let after = describe_whole(&made.built.shape).unwrap();
    let history = &made.built.history;
    assert_eq!(history.inputs.len(), 1);
    assert_eq!(history.draft_fault(), None);
    let fates = &history.inputs[0];
    // Where a point of the cube goes: at z = 10, in by 10t from each side it's on.
    let moved = |p: [f64; 3]| -> [f64; 3] {
        if p[2] == 0.0 {
            return p;
        }
        let side = |c: f64| if c == 0.0 { 10.0 * t } else { 10.0 - 10.0 * t };
        [side(p[0]), side(p[1]), p[2]]
    };
    for (n, &v) in (1u32..).zip(&before.vertices) {
        let to = image(&fates.vertices[n as usize - 1], ElementKind::Vertex);
        assert_near(
            &format!("Vertex{n}"),
            after.vertices[to as usize - 1],
            moved(v),
        );
    }
    for (n, e) in (1u32..).zip(&before.edges) {
        let to = &after.edges[image(&fates.edges[n as usize - 1], ElementKind::Edge) as usize - 1];
        let (a, b) = (moved(e.start), moved(e.end));
        let same = (to.start, to.end);
        let ends_match = |x: [f64; 3], y: [f64; 3]| (0..3).all(|i| (x[i] - y[i]).abs() <= NEAR);
        assert!(
            (ends_match(same.0, a) && ends_match(same.1, b))
                || (ends_match(same.0, b) && ends_match(same.1, a)),
            "Edge{n}: {same:?}, by hand {a:?} to {b:?}"
        );
    }
    // Each side: a trapezoid 10 wide at the bottom and 10 − 20t at the top, 10/cos 5° up its
    // slope, its centre at z = 10 (b + 2a) / 3 (a + b) and in by that times t. The bottom
    // where it was; the top a square of 10 − 20t at z = 10.
    let (b, a) = (10.0, 10.0 - 20.0 * t);
    let zc = 10.0 * (b + 2.0 * a) / (3.0 * (a + b));
    let side_area = (a + b) / 2.0 * 10.0 / libm::cos(radians(5.0));
    let faces: [([f64; 3], f64); 6] = [
        ([zc * t, 5.0, zc], side_area),
        ([10.0 - zc * t, 5.0, zc], side_area),
        ([5.0, zc * t, zc], side_area),
        ([5.0, 10.0 - zc * t, zc], side_area),
        ([5.0, 5.0, 0.0], 100.0),
        ([5.0, 5.0, 10.0], a * a),
    ];
    for (n, (centre, area)) in (1u32..).zip(faces) {
        let to = &after.faces[image(&fates.faces[n as usize - 1], ElementKind::Face) as usize - 1];
        assert_near(&format!("Face{n}'s centre"), to.centroid, centre);
        assert_close(&format!("Face{n}'s area"), to.area, area, PRECISE);
    }
}

#[test]
fn freecads_make_element_draft_and_a_cylinder_drafted_past_its_apex_are_by_hand() {
    // FreeCAD's TopoShapeExpansionTest.makeElementDraft: a unit cube's four sides at 225°,
    // −45° here, lean out by z: a section 1 + 2z across, ∫ (1 + 2z)² dz = 13/3, its centre
    // at z = (1/2 + 4/3 + 1) / (13/3) = 17/26.
    let made = drafted(&cube(1.0), &[1, 2, 3, 4], -45.0, ORIGIN, UP);
    assert_close(
        "13/3",
        13.0 / 3.0,
        integral(&[1.0, 4.0, 4.0], 0.0, 1.0),
        1e-15,
    );
    assert_solid(
        "makeElementDraft",
        &made,
        13.0 / 3.0,
        [0.5, 0.5, 17.0 / 26.0],
        [6, 12, 8],
    );
    // A cylinder r 5, h 10, its side reversed 5° about z = 50: a cone of radius
    // 5 − (50 − z) t, 0.6256 to 1.5005 (FreeCAD 1.1.3's the same); about z = 100 the radius
    // 5 − (100 − z) t is below 0 all along, the cone run through its apex onto the other
    // nappe, which OCCT builds and calls done, invalid (FreeCAD's too): refused as such.
    let t = t5();
    let cylinder = make(&Primitive::Cylinder {
        radius: 5.0,
        height: 10.0,
    })
    .unwrap();
    let a = 5.0 - 50.0 * t;
    let area = [PI * a * a, PI * 2.0 * a * t, PI * t * t];
    let volume = integral(&area, 0.0, 10.0);
    let cz = integral(&[0.0, area[0], area[1], area[2]], 0.0, 10.0) / volume;
    let made = drafted(&cylinder, &[1], -5.0, [0.0, 0.0, 50.0], UP);
    assert_solid("about z = 50", &made, volume, [0.0, 0.0, cz], [3, 3, 2]);
    assert_eq!(
        refusal(&cylinder, &[1], -5.0, [0.0, 0.0, 100.0], UP),
        Refusal::ResultInvalid {
            operation: Operation::Draft,
            edges: Vec::new(),
        }
    );
}

#[test]
fn freecads_test_draft_is_by_hand_and_its_other_way_invalid() {
    // TestDraft.testSimpleDraft: the 10 cube's top (Face6) drafted 45° about the yz plane,
    // pulled along +X, reversed. It turns about its line on x = 0 to z = 10 + x: 1,000 plus
    // a wedge 10 × 10 × 10 / 2, 1,500, its centre ((500 + 1000/3) / 150, 5, 70/9) by hand.
    let c = cube(10.0);
    let made = drafted(&c, &[6], -45.0, ORIGIN, ALONG_X);
    let cx = 10.0 * (500.0 + 1000.0 / 3.0) / 1500.0;
    let cz = 5.0 * (1000.0 + 1000.0 + 1000.0 / 3.0) / 1500.0;
    assert_solid("D", &made, 1500.0, [cx, 5.0, cz], [6, 12, 8]);
    assert_eq!(made.drafted, [6]);
    // Not reversed, it turns to z = 10 − x and meets the bottom at x = 10: a 500 wedge OCCT
    // reports done, which isn't valid (section 2, D2): refused as every invalid result is.
    assert_eq!(
        refusal(&c, &[6], 45.0, ORIGIN, ALONG_X),
        Refusal::ResultInvalid {
            operation: Operation::Draft,
            edges: Vec::new()
        }
    );
}

#[test]
fn a_cylinders_side_and_a_tangent_chain_are_drafted_by_hand() {
    // G: a cylinder r 5, h 10, its side (Face1), 5°: a cone of radius 5 − z tan 5°,
    // π ∫ (5 − zt)² dz = 655.986...; N, the cone 5 to 3 drafted the same, gives the same
    // solid.
    let t = t5();
    let r = [5.0, -t];
    let area = [PI * r[0] * r[0], PI * 2.0 * r[0] * r[1], PI * r[1] * r[1]];
    let volume = integral(&area, 0.0, 10.0);
    let cz = integral(&[0.0, area[0], area[1], area[2]], 0.0, 10.0) / volume;
    assert_close("G: the note's", volume, 655.986_820_963_281_4, 1e-12);
    let cylinder = make(&Primitive::Cylinder {
        radius: 5.0,
        height: 10.0,
    })
    .unwrap();
    let made = drafted(&cylinder, &[1], 5.0, ORIGIN, UP);
    assert_solid("G", &made, volume, [0.0, 0.0, cz], [3, 3, 2]);
    assert_eq!(made.drafted, [1]);
    let cone = make(&Primitive::Cone {
        radius1: 5.0,
        radius2: 3.0,
        height: 10.0,
    })
    .unwrap();
    let made = drafted(&cone, &[1], 5.0, ORIGIN, UP);
    assert_solid("N", &made, volume, [0.0, 0.0, cz], [3, 3, 2]);
    // H: the cube's four vertical edges filleted r 2, its x = 10 side alone listed, 5°: the
    // tangent chain drafts all four sides and four fillets. The section, a 10 square with
    // r 2 corners (area 84 + 4π, perimeter 24 + 4π), shrinks by zt all round.
    let rounded = fillet(&cube(10.0), &[1, 3, 5, 7], 2.0).unwrap().shape;
    let side = face_where(&rounded, |p| (p[0] - 10.0).abs() < 1e-9);
    let made = drafted(&rounded, &[side], 5.0, ORIGIN, UP);
    let (a0, p0) = (84.0 + 4.0 * PI, 24.0 + 4.0 * PI);
    let area = [a0, -p0 * t, PI * t * t];
    let volume = integral(&area, 0.0, 10.0);
    assert_close("H: the note's", volume, 813.722_090_259_945_7, 1e-12);
    let cz = integral(&[0.0, area[0], area[1], area[2]], 0.0, 10.0) / volume;
    assert_solid("H", &made, volume, [5.0, 5.0, cz], [10, 24, 16]);
    assert_eq!(made.drafted.len(), 8, "the chain: {:?}", made.drafted);
    assert!(made.drafted.contains(&side));
}

#[test]
fn a_boolean_result_and_a_moved_solid_are_drafted_where_they_are() {
    // K: the 10 cube less a 4 square hole at (3, 3), its four walls drafted 5° about z = 0:
    // the hole widens upward, 4 + 2zt across, 1,000 − ∫ (4 + 2zt)² dz = 759.80....
    let t = t5();
    let tool = translate(&block(4.0, 4.0, 12.0), [3.0, 3.0, -1.0])
        .unwrap()
        .shape;
    let holed = boolean(BooleanOp::Cut, &cube(10.0), &tool).unwrap().shape;
    let walls: Vec<u32> = [
        face_where(&holed, |p| (p[0] - 3.0).abs() < 1e-9),
        face_where(&holed, |p| (p[0] - 7.0).abs() < 1e-9),
        face_where(&holed, |p| (p[1] - 3.0).abs() < 1e-9),
        face_where(&holed, |p| (p[1] - 7.0).abs() < 1e-9),
    ]
    .into();
    let made = drafted(&holed, &walls, 5.0, ORIGIN, UP);
    let hole = [16.0, 16.0 * t, 4.0 * t * t];
    let volume = 1000.0 - integral(&hole, 0.0, 10.0);
    assert_close("K: the note's", volume, 759.803_380_851_857_7, 1e-12);
    let cz = (500.0 * 10.0 - integral(&[0.0, hole[0], hole[1], hole[2]], 0.0, 10.0)) / volume;
    assert_solid("K", &made, volume, [5.0, 5.0, cz], [10, 24, 16]);
    let mut sorted = walls.clone();
    sorted.sort_unstable();
    assert_eq!(made.drafted, sorted);
    // A cube moved 20 along x, its sides drafted about z = 0: A's solid, moved with it.
    let moved = translate(&cube(10.0), [20.0, 0.0, 0.0]).unwrap().shape;
    let made = drafted(&moved, &[1, 2, 3, 4], 5.0, ORIGIN, UP);
    let (volume, cz) = square_frustum(t, 0.0);
    assert_solid("A moved", &made, volume, [25.0, 5.0, cz], [6, 12, 8]);
}

#[test]
fn faces_already_at_the_angle_are_built_and_drafted_nothing() {
    // A's sides drafted 5° about z = 0, then drafted again the same: each side is at 5° off
    // the pull already, so OCCT builds it and drafts nothing (section 2's T2), every element
    // its own image. The kernel builds it; whether a draft that changes nothing is an error
    // is the feature's to say, from `drafted` (section 7.4), never from the volume.
    let once = drafted(&cube(10.0), &[1, 2, 3, 4], 5.0, ORIGIN, UP);
    let twice = drafted(&once.built.shape, &[1, 2, 3, 4], 5.0, ORIGIN, UP);
    assert_eq!(twice.drafted, Vec::<u32>::new());
    let fates = &twice.built.history.inputs[0];
    for (kind, list) in [
        (ElementKind::Face, &fates.faces),
        (ElementKind::Edge, &fates.edges),
        (ElementKind::Vertex, &fates.vertices),
    ] {
        for (n, fate) in (1u32..).zip(list.iter()) {
            assert_eq!(image(fate, kind), n, "{kind:?} {n} is its own image");
        }
    }
    let (volume, cz) = square_frustum(t5(), 0.0);
    assert_solid("twice", &twice, volume, [5.0, 5.0, cz], [6, 12, 8]);
}

#[test]
fn what_occt_cant_draft_is_refused_as_data_naming_the_face() {
    // Section 2's refusals, each OCCT's status and the element it blamed.
    let c = cube(10.0);
    // J: the top, parallel to the neutral plane: no line to turn it about.
    assert_eq!(
        refusal(&c, &[6], 5.0, ORIGIN, UP),
        Refusal::DraftAddRefused {
            face: 6,
            status: DraftStatus::FaceRecomputation,
            problem: Some(ElementRef::face(6)),
        }
    );
    // O: a sphere: OCCT drafts only planes, cylinders, and cones.
    let sphere = make(&Primitive::Sphere { radius: 5.0 }).unwrap();
    assert_eq!(
        refusal(&sphere, &[1], 5.0, ORIGIN, UP),
        Refusal::DraftAddRefused {
            face: 1,
            status: DraftStatus::FaceRecomputation,
            problem: Some(ElementRef::face(1)),
        }
    );
    // Q: the sides about xz pulled along y: the y sides are parallel to the plane, and the
    // first (Face3) is refused.
    assert_eq!(
        refusal(&c, &[1, 2, 3, 4], 5.0, ORIGIN, [0.0, 1.0, 0.0]),
        Refusal::DraftAddRefused {
            face: 3,
            status: DraftStatus::FaceRecomputation,
            problem: Some(ElementRef::face(3)),
        }
    );
    // I: the top edges filleted r 2, the four sides listed: the first side's tangent chain
    // reaches a fillet, which runs across the pull, and OCCT blames that fillet.
    let rounded = fillet(&c, &[2, 6, 10, 12], 2.0).unwrap().shape;
    let sides: Vec<u32> = [
        face_where(&rounded, |p| p[0].abs() < 1e-9),
        face_where(&rounded, |p| (p[0] - 10.0).abs() < 1e-9),
        face_where(&rounded, |p| p[1].abs() < 1e-9),
        face_where(&rounded, |p| (p[1] - 10.0).abs() < 1e-9),
    ]
    .into();
    let first = *sides.iter().min().unwrap();
    let Refusal::DraftAddRefused {
        face,
        status,
        problem: Some(problem),
    } = refusal(&rounded, &sides, 5.0, ORIGIN, UP)
    else {
        panic!("I wasn't refused at its Add");
    };
    assert_eq!((face, status), (first, DraftStatus::FaceRecomputation));
    assert_eq!(problem.kind, ElementKind::Face);
    let blamed = &describe_whole(&rounded).unwrap().faces[problem.index as usize - 1];
    assert!(
        matches!(blamed.surface, Surface::Cylinder { .. }),
        "I blames {problem}, a {:?}",
        blamed.surface
    );
    // L′: the sides at 27°, past atan ½: drafted faces meet before their ends, and the
    // build can't recompute an edge.
    let Refusal::DraftBuildRefused {
        status,
        problem: Some(edge),
    } = refusal(&c, &[1, 2, 3, 4], 27.0, ORIGIN, UP)
    else {
        panic!("L′ wasn't refused at its build");
    };
    assert_eq!(status, DraftStatus::EdgeRecomputation);
    assert_eq!(edge, ElementRef::edge(2));
    let error = draft(&c, &[1, 2, 3, 4], radians(27.0), ORIGIN, UP, UP)
        .err()
        .unwrap();
    assert_eq!(error.elements(), ["Edge2"]);
    // 26° still builds: 10 − 20 tan 26° > 0.
    let (volume, cz) = square_frustum(libm::tan(radians(26.0)), 0.0);
    assert_solid(
        "L26",
        &drafted(&c, &[1, 2, 3, 4], 26.0, ORIGIN, UP),
        volume,
        [5.0, 5.0, cz],
        [6, 12, 8],
    );
    // E6: a unit cube's six faces at −45°: the bottom, parallel to the plane, refused first
    // among those OCCT can't draft.
    assert_eq!(
        refusal(&cube(1.0), &[1, 2, 3, 4, 5, 6], -45.0, ORIGIN, UP),
        Refusal::DraftAddRefused {
            face: 5,
            status: DraftStatus::FaceRecomputation,
            problem: Some(ElementRef::face(5)),
        }
    );
}

#[test]
fn values_and_shapes_a_draft_cant_take_are_refused_before_occt() {
    let c = cube(10.0);
    let refused = |faces: &[u32], angle: f64, point: [f64; 3], normal: [f64; 3], pull: [f64; 3]| {
        draft(&c, faces, angle, point, normal, pull)
            .err()
            .map(|e| (e.kind(), e.refusal().parameter().map(str::to_owned)))
    };
    let five = radians(5.0);
    for (faces, angle, point, normal, pull, parameter) in [
        (vec![], five, ORIGIN, UP, UP, "faces"),
        (vec![1, 1], five, ORIGIN, UP, UP, "faces"),
        (vec![1], 1e-4, ORIGIN, UP, UP, "angle"),
        (vec![1], -1e-4, ORIGIN, UP, UP, "angle"),
        (vec![1], 0.0, ORIGIN, UP, UP, "angle"),
        (vec![1], FRAC_PI_2, ORIGIN, UP, UP, "angle"),
        (vec![1], f64::NAN, ORIGIN, UP, UP, "angle"),
        (vec![1], five, [f64::INFINITY, 0.0, 0.0], UP, UP, "point"),
        (vec![1], five, ORIGIN, [0.0, 0.0, 2.0], UP, "normal"),
        (vec![1], five, ORIGIN, UP, [0.0, 0.0, 0.0], "pull"),
    ] {
        assert_eq!(
            refused(&faces, angle, point, normal, pull),
            Some((KernelErrorKind::InvalidInput, Some(parameter.to_owned()))),
            "{faces:?} {angle} {point:?} {normal:?} {pull:?}"
        );
    }
    // Just past OCCT's floor (0.005729578°, in whole nanodegrees) is taken.
    assert!(draft(&c, &[1], radians(0.005_729_578), ORIGIN, UP, UP).is_ok());
    // A face the cube hasn't.
    assert_eq!(
        draft(&c, &[1, 7], five, ORIGIN, UP, UP)
            .err()
            .map(|e| e.refusal().clone()),
        Some(Refusal::ElementMissing {
            parameter: "faces".to_owned(),
            element: ElementRef::face(7),
            count: 6,
        })
    );
    // Two solids apart: a draft is of one solid.
    let apart = translate(&c, [40.0, 0.0, 0.0]).unwrap().shape;
    let two = boolean(BooleanOp::Fuse, &c, &apart).unwrap().shape;
    assert_eq!(
        draft(&two, &[1], five, ORIGIN, UP, UP)
            .err()
            .map(|e| e.refusal().clone()),
        Some(Refusal::NotOneSolid {
            operation: Operation::Draft,
            solids: 2,
            loose: LooseElements::default(),
        })
    );
}

#[test]
fn faces_are_a_set_and_the_input_is_left_as_it_was() {
    let c = cube(10.0);
    let before = to_brep(&c).unwrap();
    let ordered = drafted(&c, &[1, 2, 3, 4], 5.0, ORIGIN, UP);
    let shuffled = drafted(&c, &[4, 1, 3, 2], 5.0, ORIGIN, UP);
    assert_eq!(
        to_brep(&ordered.built.shape).unwrap(),
        to_brep(&shuffled.built.shape).unwrap()
    );
    assert_eq!(ordered.built.history, shuffled.built.history);
    assert_eq!(ordered.drafted, shuffled.drafted);
    assert_eq!(
        to_brep(&c).unwrap(),
        before,
        "the input's bytes after two drafts"
    );
}

#[test]
fn every_refusal_reads_as_its_kind() {
    let c = cube(10.0);
    let kind = |faces: &[u32], degrees: f64, normal: [f64; 3]| {
        draft(&c, faces, radians(degrees), ORIGIN, normal, normal)
            .err()
            .unwrap()
    };
    assert_eq!(kind(&[], 5.0, UP).kind(), KernelErrorKind::InvalidInput);
    assert_eq!(kind(&[7], 5.0, UP).kind(), KernelErrorKind::InvalidInput);
    let top = kind(&[6], 5.0, UP);
    assert_eq!(top.kind(), KernelErrorKind::Failed);
    assert_eq!(top.elements(), ["Face6"]);
    assert_eq!(
        kind(&[1, 2, 3, 4], 27.0, UP).kind(),
        KernelErrorKind::Failed
    );
    assert_eq!(
        kind(&[6], 45.0, ALONG_X).kind(),
        KernelErrorKind::InvalidResult
    );
}

fn request(c: &ShapeData, faces: &[u32]) -> KernelRequest<DraftedData> {
    KernelRequest::draft(c, faces, radians(5.0), ORIGIN, UP, UP).unwrap()
}

#[test]
fn through_the_worker_a_refusal_is_data_and_the_bytes_are_the_same_everywhere() {
    let mut k = kernel();
    let c = k
        .make(Primitive::Box {
            dx: 10.0,
            dy: 10.0,
            dz: 10.0,
        })
        .unwrap();
    let sides = [1, 2, 3, 4];
    let first = k.run(request(&c, &sides)).unwrap();
    let again = k.run(request(&c, &sides)).unwrap();
    let mut other = kernel();
    let elsewhere = other.run(request(&c, &sides)).unwrap();
    let pool = KernelPool::start_workers(std::path::Path::new(WORKER), 1).unwrap();
    let pooled = match pool
        .submit(Generation(0), request(&c, &sides))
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
        assert_eq!(made, &first, "{what}");
    }
    assert_eq!(first.drafted, sides);
    let (volume, _) = square_frustum(t5(), 0.0);
    assert_close(
        "volume",
        k.summarize(&first.built.shape).unwrap().volume,
        volume,
        PRECISE,
    );
    // The top, refused by the worker as data: the core's error names it, and the faces.
    let error = k.draft(&c, &[6], radians(5.0), ORIGIN, UP, UP).unwrap_err();
    assert_eq!(error.code(), ErrorCode::KernelFailed);
    assert_eq!(error.elements(), ["Face6"]);
    assert_eq!(error.parameter(), Some("faces"));
    // The worker is still there.
    assert!(k.run(request(&c, &sides)).is_ok());
}

#[test]
fn values_the_core_can_judge_are_refused_before_sending() {
    let mut k = kernel();
    let c = k
        .make(Primitive::Box {
            dx: 10.0,
            dy: 10.0,
            dz: 10.0,
        })
        .unwrap();
    let sent = k.requests_sent();
    for (faces, angle, parameter) in [
        (vec![1], 1e-4, "angle"),
        (vec![1], FRAC_PI_2, "angle"),
        (vec![], 0.1, "faces"),
        (vec![2, 2], 0.1, "faces"),
    ] {
        let Err(error) = KernelRequest::draft(&c, &faces, angle, ORIGIN, UP, UP) else {
            panic!("{faces:?} at {angle} was sent");
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.parameter(), Some(parameter));
    }
    assert_eq!(k.requests_sent(), sent, "nothing reached the worker");
}
