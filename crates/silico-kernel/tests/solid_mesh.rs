//! Solids meshed by the mesh worker, for a study (docs/design/simulation.md, sections 4.1 and 5).
//! Every mesh here is checked by the core first, as a study's is. What it's then compared with is
//! worked out by hand (volumes, and how many pieces an edge is in), or is OCCT's distance from
//! each node to the face or edge the worker says it's on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::path::Path;
use std::time::{Duration, Instant};

use super::brep_fixture::{text, with_crc};
use super::close::assert_close;
use super::cube_elements::cube;
use super::exported::data;
use super::face_where::face_where;
use super::geometry::{cone, cut, cylinder, moved, torus};
use super::helix_profiles::{Z, rectangle};
use super::imports;
use super::kernel::mesher;
use super::meshing::{
    STUDY, assert_on_their_own, checked, edges_followed, made, meshed, pieces, sizes, volume,
};
use super::sweep_curves::{arc, circle, face, line, path, reversed};
use super::wait::WAIT;

use sha2::{Digest, Sha256};
use silico_core::ErrorCode;
use silico_core::mesh_worker::{Mesher as _, NoMesh, StopMesh};
use silico_core::simulation::{Piece, Sizes, Unsound};
use silico_core::worker::{Worker, WorkerKind};
use silico_kernel::{
    BooleanOp, Primitive, Shape, SketchPlane, boolean, describe_whole, fillet, from_brep,
    from_text_brep, helix, make, make_box, make_faces, prism, revolution, summarize, sweep_along,
    test_ops, thick_solid, to_brep,
};
use silico_protocol::vec3::{cross, dot, norm, sub};
use silico_protocol::{
    Blob, EdgeCurve, EdgeDescription, FaceDescription, Generation, Hand, MeshSolid, Op, Reply,
    ShapeData, SolidMesh, Surface, SweepOrientation, SweepPath, ThickJoin,
};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-mesh-worker");

/// How far a volume or a length may be from one by hand, relative to it, where the mesh is exact:
/// the roundings of some thousand sums.
const EXACT: f64 = 1e-12;

// ---- What a mesh is ---------------------------------------------------------------------

#[test]
fn a_box_is_filled_whole_and_each_edge_is_cut_to_the_size() {
    // 10 × 20 × 30 at 5 mm: 2, 4, and 6 pieces along its edges, four edges each way.
    let shape = make_box(10.0, 20.0, 30.0).unwrap();
    let made = made(&shape, sizes(5.0, 1.0)).unwrap();
    assert_on_their_own("the box", &shape, &made, 1);
    let sound = checked(&shape, made).unwrap();
    assert_close("volume", volume(sound.mesh()), 6000.0, EXACT);
    let edges = describe_whole(&shape).unwrap().edges;
    let by_hand: BTreeMap<u32, usize> = (1..)
        .zip(&edges)
        .map(|(edge, d)| (edge, (d.length / 5.0).round() as usize))
        .collect();
    assert_eq!(by_hand.values().sum::<usize>(), 48);
    assert_eq!(pieces(&sound), by_hand);
}

#[test]
fn a_circle_has_as_many_elements_round_it_as_are_asked_for() {
    // A cylinder r 5, 20 high, of elements as large as 10 mm: only its curve makes them smaller.
    // The middles lie on the circle, so each piece is a parabola through three of its points. It
    // cuts the circle's area short by (θ − sin θ)/2 − (2/3)(2 sin(θ/2))(1 − cos(θ/2)) of r² for
    // a piece of angle θ: by 1.55e-4 of it for 12 pieces, where straight ones would by 4.5e-2.
    let shape = cylinder(5.0, 20.0);
    for per_turn in [12, 24] {
        let sound = meshed(
            &shape,
            Sizes {
                per_turn,
                ..sizes(10.0, 0.5)
            },
        )
        .unwrap();
        let turns = f64::from(per_turn);
        let theta = 2.0 * PI / turns;
        let half = theta / 2.0;
        let short = (theta - libm::sin(theta)) / 2.0
            - 4.0 / 3.0 * libm::sin(half) * (1.0 - libm::cos(half));
        // Twice that, for the triangles between, which turn further than the edges' pieces do.
        let within = 2.0 * turns * short / PI;
        assert_close("volume", volume(sound.mesh()), 500.0 * PI, within);
        let edges = describe_whole(&shape).unwrap().edges;
        let round: Vec<usize> = pieces(&sound)
            .into_iter()
            .filter(|(edge, _)| (edges[*edge as usize - 1].length - 10.0 * PI).abs() < 1e-9)
            .map(|(_, pieces)| pieces)
            .collect();
        assert_eq!(round, [per_turn as usize; 2], "round each end");
    }
}

#[test]
fn a_curve_tighter_than_the_least_size_is_followed_only_to_it() {
    // A circle r 0.5, 3.14 mm round: 12 elements of 0.26 mm where the least is 0.2, and 7 where
    // it's 1, which are 0.45 mm. That's the fewest Gmsh puts round a circle, however small
    // (`Mesh.MinimumCircleNodes`, in its source).
    let shape = cylinder(0.5, 20.0);
    let edges = describe_whole(&shape).unwrap().edges;
    let round = |least| {
        let sound = meshed(&shape, sizes(5.0, least)).unwrap();
        let ends = |(edge, _): &(u32, usize)| (edges[*edge as usize - 1].length - PI).abs() < 1e-9;
        let ends: Vec<_> = pieces(&sound).into_iter().filter(ends).collect();
        assert_eq!(ends.len(), 2);
        ends[0].1
    };
    assert_eq!(round(0.2), 12);
    assert_eq!(round(1.0), 7);
}

// ---- How fast its elements grow ---------------------------------------------------------

#[test]
fn elements_grow_no_faster_than_asked_from_a_small_hole() {
    // A block 40 × 40 × 10 with a hole r 1 down its middle, of elements as large as 8 mm. Round
    // the hole they're 2π/12 = 0.524 mm, and the ones d from it may be 0.3 d larger. Meshing
    // comes close to a size and not to it, so a few are half as large again as they may be, and
    // none twice. Let grow as they like, hundreds are.
    let drill = moved(&cylinder(1.0, 20.0), [0.0, 0.0, -5.0]);
    let block = moved(&make_box(40.0, 40.0, 10.0).unwrap(), [-20.0, -20.0, 0.0]);
    let shape = cut(&block, &drill);
    let past = |growth: f64, times: f64| {
        let sizes = Sizes {
            growth,
            ..sizes(8.0, 0.5)
        };
        let sound = meshed(&shape, sizes).unwrap();
        let mesh = sound.mesh();
        let nodes = |element: &[u32; 10]| [0, 1, 2, 3].map(|k| mesh.nodes()[element[k] as usize]);
        let too_large = mesh.elements().iter().map(nodes).filter(|corners| {
            let [x, y, _] = [0, 1, 2].map(|k| corners.iter().map(|c| c[k]).sum::<f64>() / 4.0);
            let may_be = 2.0 * PI / 12.0 + 0.3 * (libm::hypot(x, y) - 1.0);
            let sides = (0..4).flat_map(|a| (0..a).map(move |b| (a, b)));
            let sides = sides.map(|(a, b)| norm(sub(corners[a], corners[b])));
            sides.sum::<f64>() / 6.0 > times * may_be.min(8.0)
        });
        (too_large.count(), mesh.elements().len())
    };
    let (half_again, all) = past(0.3, 1.5);
    assert!(half_again * 20 < all, "{half_again} of {all}");
    assert_eq!(past(0.3, 2.0).0, 0);
    let (twice, all) = past(1e3, 2.0);
    assert!(twice > 200, "{twice} of {all}");
}

#[test]
fn an_edge_beside_a_small_hole_is_cut_as_finely_as_it_may_grow() {
    // The hole r 1 half a millimetre inside a block's side. The side's two long edges, 40 mm,
    // would be 5 pieces each at 8 mm if nothing were beside them. By the hole they may be its
    // circle's piece, 2 sin 15° = 0.518 mm, and 0.3 mm more for each mm to it: the integral of
    // 1 ÷ that along the edge, by hand, is 18.1 pieces.
    let drill = moved(&cylinder(1.0, 20.0), [0.0, 1.5, -5.0]);
    let block = moved(&make_box(40.0, 40.0, 10.0).unwrap(), [-20.0, 0.0, 0.0]);
    let shape = cut(&block, &drill);
    let pieces = pieces(&meshed(&shape, sizes(8.0, 0.5)).unwrap());
    let along = |axis: usize, at: f64| {
        [0.0, 10.0].map(|z| {
            let there = |p: [f64; 3]| (p[axis] - at).abs() < 1e-9 && (p[2] - z).abs() < 1e-9;
            pieces[&edge_where(&shape, there)]
        })
    };
    let [low, high] = along(1, 0.0);
    assert!((18..=19).contains(&low), "{pieces:?}");
    // The block is the same upside down and left to right, and edges are cut alike there: each
    // is held to every other's pieces as they first were, whatever the edges' order.
    assert_eq!(low, high);
    let [left, right] = [along(0, -20.0), along(0, 20.0)];
    assert_eq!([left, right], [[left[0]; 2]; 2]);
    // The two long edges far from it are held back by the upright ones alone, 10 mm each and so
    // two pieces of 5 mm: 5 mm at each end, then 0.3 mm more for each mm, up to 8 mm. That's
    // 2 ln(8/5) ÷ 0.3 + 20 ÷ 8 = 5.6 pieces, where nothing beside them would leave 5.
    assert_eq!(along(1, 40.0), [6, 6]);
}

// ---- Whose each facet and piece is ------------------------------------------------------

#[test]
fn two_edges_that_join_the_same_two_faces_are_told_apart() {
    let shape = flatted_shaft();
    let made = made(&shape, sizes(4.0, 0.8)).unwrap();
    for y in [4.0, -4.0] {
        let there = |at: [f64; 3]| on_the_flats_side(at, y);
        let edge = edge_where(&shape, there);
        let mut along = 0.0;
        for piece in made.pieces.iter().filter(|piece| piece.edge == edge) {
            let nodes = piece.nodes.map(|node| made.nodes[node as usize]);
            assert!(
                nodes.into_iter().all(there),
                "Edge{edge}, at y = {y}: {nodes:?}"
            );
            along += (nodes[1][2] - nodes[0][2]).abs();
        }
        assert_close("the edge's pieces", along, 20.0, EXACT);
    }
    assert_on_their_own("the shaft", &shape, &made, 1);
    checked(&shape, made).unwrap();
}

#[test]
fn a_piece_left_out_or_inside_a_face_or_said_to_be_another_edges_is_found() {
    // The three mistakes the core can't find (docs/design/simulation.md, 4.1), each made in a
    // sound mesh, and found by what every mesh in these tests is put through.
    let shape = cylinder(5.0, 20.0);
    let sound = made(&shape, sizes(4.0, 0.8)).unwrap();
    edges_followed(&shape, &sound).unwrap();
    // Its one straight edge is its wall's seam.
    let edges = describe_whole(&shape).unwrap().edges;
    let straight = |edge: &EdgeDescription| edge.curve == EdgeCurve::Line;
    let seam = edges.iter().position(straight).unwrap() as u32 + 1;
    let on_the_seam = |piece: &Piece| piece.edge == seam;
    let middle = sound.pieces.iter().position(on_the_seam).unwrap() + 2;
    let mut one_out = sound.clone();
    assert_eq!(one_out.pieces.remove(middle).edge, seam);
    let mut all_out = sound.clone();
    all_out.pieces.retain(|piece| !on_the_seam(piece));
    // A side of a facet of its wall that touches no edge.
    let mut inside = sound.clone();
    let wall = |[x, y, z]: [f64; 3]| libm::hypot(x, y) > 4.9 && z > 3.0 && z < 17.0 && x < 0.0;
    let mut facets = sound.facets.iter().map(|(_, facet)| facet.nodes);
    let away = |nodes: &[u32; 6]| nodes.iter().all(|&node| wall(sound.nodes[node as usize]));
    let [a, b, _, ab, ..] = facets.find(away).unwrap();
    inside.pieces[middle].nodes = [a, b, ab];
    // Two edges between the same two faces, one's piece said to be the other's.
    let shaft = flatted_shaft();
    let flat = made(&shaft, sizes(4.0, 0.8)).unwrap();
    let [one, other] = [4.0, -4.0].map(|y| edge_where(&shaft, |at| on_the_flats_side(at, y)));
    let mut swapped = flat.clone();
    let piece = swapped.pieces.iter_mut().find(|piece| piece.edge == one);
    piece.unwrap().edge = other;
    for (what, shape, wrong) in [
        ("a seam's piece left out", &shape, one_out),
        ("all a seam's pieces left out", &shape, all_out),
        ("a seam's piece inside the wall", &shape, inside),
        ("one edge's piece said to be another's", &shaft, swapped),
    ] {
        assert!(edges_followed(shape, &wrong).is_err(), "{what}");
    }
}

/// A shaft r 5, 20 long, with a flat at x = 3: the flat and the round meet along two lines, at
/// y = 4 and y = −4, which the faces they join can't tell apart.
fn flatted_shaft() -> Shape {
    let away = moved(&make_box(10.0, 20.0, 40.0).unwrap(), [3.0, -10.0, -10.0]);
    cut(&cylinder(5.0, 20.0), &away)
}

/// Whether a point is on the line where the shaft's flat meets its round at `y`.
fn on_the_flats_side([x, at, _]: [f64; 3], y: f64) -> bool {
    (x - 3.0).abs() < 1e-9 && (at - y).abs() < 1e-9
}

/// The number of the one edge of `shape` whose ends and middle are all `at`.
fn edge_where(shape: &Shape, at: impl Fn([f64; 3]) -> bool) -> u32 {
    let edges = describe_whole(shape).unwrap().edges;
    let there: Vec<u32> = (1..)
        .zip(&edges)
        .filter(|(_, edge)| [edge.start, edge.middle, edge.end].into_iter().all(&at))
        .map(|(edge, _)| edge)
        .collect();
    assert_eq!(there.len(), 1, "{there:?}");
    there[0]
}

#[test]
fn a_bracket_a_plate_and_an_enclosure_are_meshed_each_node_on_its_own_face() {
    // An angle bracket 40 × 30 × 30 of 4 mm, its inside corner rounded to 5 mm, a hole r 3
    // through its foot.
    let foot = make_box(40.0, 30.0, 4.0).unwrap();
    let back = make_box(4.0, 30.0, 30.0).unwrap();
    let angle = boolean(BooleanOp::Fuse, &foot, &back).unwrap().shape;
    let corner = edge_where(&angle, |[x, _, z]| {
        (x - 4.0).abs() < 1e-9 && (z - 4.0).abs() < 1e-9
    });
    let rounded = fillet(&angle, &[corner], 5.0).unwrap().shape;
    let drill = moved(&cylinder(3.0, 10.0), [25.0, 15.0, -3.0]);
    let bracket = cut(&rounded, &drill);
    // The corner's fillet adds (1 − π/4) r² along it.
    let bracket_volume =
        (40.0 * 4.0 + 26.0 * 4.0 + (1.0 - PI / 4.0) * 25.0) * 30.0 - 4.0 * 9.0 * PI;
    // A plate 60 × 40 × 5 with four holes r 4.
    let holes = [[10.0, 10.0], [50.0, 10.0], [10.0, 30.0], [50.0, 30.0]];
    let plate = holes
        .iter()
        .fold(make_box(60.0, 40.0, 5.0).unwrap(), |plate, &[x, y]| {
            cut(&plate, &moved(&cylinder(4.0, 9.0), [x, y, -2.0]))
        });
    let plate_volume = 60.0 * 40.0 * 5.0 - 4.0 * 16.0 * PI * 5.0;
    // A box 50 × 40 × 30, its top taken off, with walls 2 mm thick.
    let block = make_box(50.0, 40.0, 30.0).unwrap();
    let top = face_where(&block, |[_, _, z]| (z - 30.0).abs() < 1e-9);
    let enclosure = thick_solid(&block, &[top], -2.0, ThickJoin::Intersection)
        .unwrap()
        .shape;
    let enclosure_volume = 50.0 * 40.0 * 30.0 - 46.0 * 36.0 * 28.0;
    for (what, shape, by_hand, size, within) in [
        ("the bracket", bracket, bracket_volume, 4.0, 1e-4),
        ("the plate", plate, plate_volume, 5.0, 1e-4),
        ("the enclosure", enclosure, enclosure_volume, 4.0, EXACT),
    ] {
        let made = made(&shape, sizes(size, size / 5.0)).unwrap();
        assert_on_their_own(what, &shape, &made, 4);
        let sound = checked(&shape, made).unwrap();
        assert_close(what, volume(sound.mesh()), by_hand, within);
    }
}

#[test]
fn a_real_part_is_meshed_whole_each_node_on_its_own_face() {
    let shape = ctc_01();
    let made = made(&shape, sizes(48.931_8, 9.786_36)).unwrap();
    assert_on_their_own("CTC 01", &shape, &made, 40);
    checked(&shape, made).unwrap();
}

#[test]
fn a_real_corner_with_an_edge_far_shorter_than_its_elements_is_meshed_whole() {
    // A corner of NIST's CTC 02, as it's stored (the fixtures' README), with an edge 87 nm long. The
    // elements there are all but flat, and Netgen's optimizer, in Gmsh, turned others inside out to
    // be rid of them (Gmsh's patch 0003). Unpatched, the worker crashed at each of these sizes.
    let sent = with_crc(text("nist_ctc_02_corner.bin"));
    let shape = from_brep(&sent).unwrap();
    let edges = describe_whole(&shape).unwrap().edges;
    assert!(edges.iter().any(|edge| (8e-5..9e-5).contains(&edge.length)));
    let given = ShapeData::unchecked(Blob::inline(sent));
    // OCCT's own volume, whose curved faces Gmsh's elements follow to so much of it.
    let by_occt = summarize(&shape).unwrap().volume;
    for size in [14.0, 28.891_344, 51.0, 60.0] {
        let made = mesher().mesh(&given, sizes(size, size / 5.0), STUDY, &|_| ());
        let sound = checked(&shape, made.unwrap()).unwrap();
        assert_close(&format!("at {size}"), volume(sound.mesh()), by_occt, 1e-3);
    }
}

/// NIST's CTC 01 (the fixtures' README): its one solid, without the point the file has beside it.
/// The text's last words say which of its shapes is the whole, numbered from its last.
fn ctc_01() -> Shape {
    let text = String::from_utf8(text("nist_ctc_01_asme1_ap242-e1.brep")).unwrap();
    let before = text.strip_suffix("+1 0 ").unwrap();
    from_text_brep(format!("{before}+4 0 ").as_bytes()).unwrap()
}

// ---- The cuts ---------------------------------------------------------------------------

/// The least element a solid is cut for, where a test isn't about it.
const LEAST: f64 = 0.5;

/// The angle by hand under which a wall is cut near its point: four even triangles'.
const FOUR: f64 = 240.0;

/// What a solid's faces and edges were cut into, by their numbers, and the edges the cuts made.
struct CutUp {
    faces: BTreeMap<u32, Vec<FaceDescription>>,
    edges: BTreeMap<u32, Vec<EdgeDescription>>,
    made: Vec<EdgeDescription>,
}

/// What `shape` is cut into for elements of `least` or more. It has to be as sound as it was, of
/// the same volume and area to `within`, and every face and edge that isn't cut the one it was.
fn cut_up(what: &str, shape: &Shape, least: f64, within: f64) -> CutUp {
    let of = test_ops::cut_for_mesher(shape, least).unwrap();
    assert!(of.uncut.is_empty(), "{what}: {:?}", of.uncut);
    let (was, is) = (summarize(shape).unwrap(), summarize(&of.shape).unwrap());
    assert!(was.valid && is.valid, "{what}");
    assert_close(what, is.volume, was.volume, within);
    assert_close(what, is.area, was.area, within);
    let (was, is) = (
        describe_whole(shape).unwrap(),
        describe_whole(&of.shape).unwrap(),
    );
    let (mut faces, mut edges) = (BTreeMap::<_, Vec<_>>::new(), BTreeMap::<_, Vec<_>>::new());
    for (&number, face) in of.faces.iter().zip(is.faces) {
        faces.entry(number).or_default().push(face);
    }
    for (&number, edge) in of.edges.iter().zip(is.edges) {
        edges.entry(number).or_default().push(edge);
    }
    let made = edges.remove(&0).unwrap_or_default();
    for (number, face) in (1..).zip(&was.faces) {
        let pieces = &faces[&number];
        if pieces.len() == 1 {
            assert_eq!(&pieces[0], face, "{what}: Face{number}");
            faces.remove(&number);
            continue;
        }
        for piece in pieces {
            assert_eq!(piece.orientation, face.orientation, "{what}: Face{number}");
        }
        let whole = pieces.iter().map(|piece| piece.area).sum();
        assert_close(what, whole, face.area, within);
    }
    for (number, edge) in (1..).zip(&was.edges) {
        let pieces = &edges[&number];
        if pieces.len() == 1 {
            assert_eq!(&pieces[0], edge, "{what}: Edge{number}");
            edges.remove(&number);
            continue;
        }
        let whole: f64 = pieces.iter().map(|piece| piece.length).sum();
        assert!((whole - edge.length).abs() < 1e-9, "{what}: Edge{number}");
    }
    // None of a number the solid hasn't.
    let over = |numbers: Vec<&u32>, of: usize| numbers.iter().any(|&&n| n == 0 || n as usize > of);
    assert!(!over(faces.keys().collect(), was.faces.len()), "{what}");
    assert!(!over(edges.keys().collect(), was.edges.len()), "{what}");
    CutUp { faces, edges, made }
}

/// A block 40 × 40 × 20 with a ring r 3 about a circle r 10 hollowed out inside it: seven faces,
/// one a whole torus.
fn hollowed_block() -> Shape {
    let block = make_box(40.0, 40.0, 20.0).unwrap();
    cut(&block, &moved(&torus(10.0, 3.0), [20.0, 20.0, 10.0]))
}

#[test]
fn a_whole_torus_is_cut_in_four_and_nothing_else_of_its_solid_moves() {
    // By hand: a torus has 4π²Rr of area round 2π²Rr², and its own two circles cross at one
    // point. Two more, half way round from them, cut it into four of the same area and each of
    // its own circles in half, and are in two halves themselves.
    for (what, shape, [ring, tube]) in [
        ("a torus", torus(10.0, 3.0), [10.0, 3.0]),
        (
            "a moved torus",
            moved(&torus(10.0, 3.0), [7.0, -5.0, 11.0]),
            [10.0, 3.0],
        ),
        ("a swept torus", far_side_torus(), [20.0, 2.0]),
        (
            "a block with one hollowed out",
            hollowed_block(),
            [10.0, 3.0],
        ),
    ] {
        let faces = describe_whole(&shape).unwrap().faces;
        let whole = |face: &FaceDescription| matches!(face.surface, Surface::Torus { .. });
        let own = 1 + faces.iter().position(whole).unwrap() as u32;
        let cut = cut_up(what, &shape, LEAST, EXACT);
        assert_eq!(cut.faces.keys().collect::<Vec<_>>(), [&own], "{what}");
        assert_eq!(cut.faces[&own].len(), 4, "{what}");
        for piece in &cut.faces[&own] {
            assert_close(what, piece.area, PI * PI * ring * tube, 1e-9);
        }
        // Its two circles in halves, and the four halves of the two it was cut by.
        assert_eq!(cut.edges.len(), 2, "{what}");
        for halves in cut.edges.values() {
            assert_eq!(halves.len(), 2, "{what}");
            assert_close(what, halves[0].length, halves[1].length, 1e-9);
        }
        assert_eq!(cut.made.len(), 4, "{what}");
    }
}

/// A torus r 3 about a circle r 10 with a hole r 1 drilled through it along Z at each of these
/// places round it, in degrees.
fn drilled_ring(at: &[f64]) -> Shape {
    at.iter().fold(torus(10.0, 3.0), |ring, degrees| {
        let turned = degrees.to_radians();
        let at = [10.0 * libm::cos(turned), 10.0 * libm::sin(turned), -5.0];
        cut(&ring, &moved(&cylinder(1.0, 10.0), at))
    })
}

/// The volume a hole r 1 through that torus takes, worked out as a sum over the hole's disc of how
/// much of it is in the tube there: `through` at each point.
fn drilled(through: impl Fn(f64, f64) -> f64) -> f64 {
    const STEPS: u32 = 400;
    let step = |i: u32| (f64::from(i) + 0.5) / f64::from(STEPS);
    let cells = (0..STEPS).flat_map(|i| (0..STEPS).map(move |j| (step(i), 2.0 * PI * step(j))));
    let each = cells.map(|(r, turned)| r * through(r * libm::cos(turned), r * libm::sin(turned)));
    each.sum::<f64>() * 2.0 * PI / f64::from(STEPS * STEPS)
}

/// The same torus drilled from its side, through the middle of its hole's far wall: along X, across
/// both the circles half way round from its own.
fn side_drilled_ring() -> Shape {
    let along_x = face(SketchPlane::Yz, vec![circle([0.0, 0.0], 1.0)], Vec::new());
    let drill = prism(&along_x, [-15.0, 0.0, 0.0], [10.0, 0.0, 0.0]).unwrap();
    cut(&torus(10.0, 3.0), &drill.shape)
}

#[test]
fn a_whole_torus_is_cut_clear_of_what_else_is_on_it() {
    // By hand, the cuts are at 180° round both ways; or, where that's across a hole, at 165°, 150°,
    // 135°, or 120°. A hole r 1 is 5.7° either way of its middle round the ring, and 19.5° round the
    // tube.
    for (what, shape, cut_at) in [
        ("away from the cuts", drilled_ring(&[90.0]), 180.0),
        ("where they'd be", drilled_ring(&[180.0]), 165.0),
        ("in two places", drilled_ring(&[180.0, 165.0]), 150.0),
        ("from its side", side_drilled_ring(), 150.0),
    ] {
        let cut = cut_up(what, &shape, LEAST, 1e-8);
        let pieces: Vec<_> = cut.faces.values().map(Vec::len).collect();
        assert_eq!(pieces, [4], "{what}");
        // The two circles it's cut along: round the tube at that angle, which is where that one's
        // middle is, and round the ring where the tube is turned as far.
        let turned = f64::to_radians(cut_at);
        let (across, up) = (libm::cos(turned), libm::sin(turned));
        let round_the_tube = |p: [f64; 3]| (p[0] * up - p[1] * across).abs() < 1e-9;
        let round_the_ring = |p: [f64; 3]| (p[2] - 3.0 * up).abs() < 1e-9;
        for on in [
            &round_the_tube as &dyn Fn([f64; 3]) -> bool,
            &round_the_ring,
        ] {
            let along = cut.made.iter();
            let along = along.filter(|e| [e.start, e.middle, e.end].into_iter().all(on));
            assert_eq!(along.count(), 2, "{what}: {:?}", cut.made);
        }
    }
}

#[test]
fn a_drilled_ring_is_meshed_whole() {
    let ring = 180.0 * PI * PI;
    // Along Z, at (x, y) of its disc, the tube is 2√(9 − (ρ − 10)²) deep, ρ from the ring's axis.
    let down = drilled(|x, y| {
        let out = libm::hypot(10.0 + x, y) - 10.0;
        2.0 * (9.0 - out * out).sqrt()
    });
    // Along X at (y, z), it's between √((10 ± √(9 − z²))² − y²).
    let across = drilled(|y, z| {
        let half = (9.0 - z * z).sqrt();
        let x = |out: f64| (out * out - y * y).sqrt();
        x(10.0 + half) - x(10.0 - half)
    });
    // Drilled at every place it could be cut, it's left as it is, and has the holes' own edges for
    // Gmsh to start from.
    let all_five = [180.0, 165.0, 150.0, 135.0, 120.0];
    for (what, shape, by_hand, parts) in [
        ("away from the cuts", drilled_ring(&[90.0]), ring - down, 4),
        ("where they'd be", drilled_ring(&[180.0]), ring - down, 4),
        (
            "in two places",
            drilled_ring(&[180.0, 165.0]),
            ring - 2.0 * down,
            4,
        ),
        ("from its side", side_drilled_ring(), ring - across, 4),
        ("at all five", drilled_ring(&all_five), ring - 5.0 * down, 1),
    ] {
        let of = test_ops::cut_for_mesher(&shape, 0.6).unwrap();
        let rings = of.faces.iter().filter(|&&face| face == 1).count();
        assert_eq!((rings, of.uncut), (parts, vec![]), "{what}");
        let made = made(&shape, sizes(3.0, 0.6)).unwrap();
        assert_on_their_own(what, &shape, &made, 10);
        let sound = checked(&shape, made).unwrap();
        assert_close(what, volume(sound.mesh()), by_hand, 2e-4);
    }
}

#[test]
fn a_point_two_walls_share_is_left_as_it_is_and_refused() {
    // A cone's shell, r 5 outside and 3 inside, both walls to one point 12 up: the body is nothing
    // thick there. With each wall cut near the point Gmsh refuses it as well, since they still
    // cross.
    let corners = [[3.0, 0.0], [5.0, 0.0], [0.0, 12.0]];
    let sides = [(0, 1), (1, 2), (2, 0)].map(|(a, b)| line(corners[a], corners[b]));
    let profile = face(SketchPlane::Xz, sides.to_vec(), Vec::new());
    let shape = revolution(&profile, &Z, 0.0, 2.0 * PI).unwrap().shape;
    let of = test_ops::cut_for_mesher(&shape, LEAST).unwrap();
    assert_eq!((of.faces, of.uncut), (vec![1, 2, 3], vec![]));
    let all = describe_whole(&shape).unwrap();
    for size in [0.68, 1.36, 2.04, 5.0] {
        let NoMesh::Unsound(Unsound { cause, faces }) =
            made(&shape, sizes(size, size / 5.0)).unwrap_err()
        else {
            panic!("at {size}");
        };
        let walls = faces.iter().map(|&face| &all.faces[face as usize - 1]);
        let walls = walls.filter(|face| !matches!(face.surface, Surface::Plane { .. }));
        assert!(walls.count() == faces.len() && !faces.is_empty(), "{cause}");
    }
}

/// An arc r 10 through (0, 0), (2, 6), and (0, 12), or (−2, 6), turned about the line between its
/// ends: one wall, with a point at either end. The two are one shape, begun half a turn apart.
fn lemon(side: f64) -> Shape {
    let half = libm::asin(0.6);
    let middle = if side > 0.0 { 0.0 } else { PI };
    let (from, to) = (middle - side * half, middle + side * half);
    let round = arc([-8.0 * side, 6.0], 10.0, from, to, [0.0, 0.0], [0.0, 12.0]);
    let outer = vec![round, line([0.0, 12.0], [0.0, 0.0])];
    let outer = if side > 0.0 { outer } else { reversed(outer) };
    let profile = face(SketchPlane::Xz, outer, Vec::new());
    revolution(&profile, &Z, 0.0, 2.0 * PI).unwrap().shape
}

/// Its volume: x² = (√(100 − t²) − 8)² turned about its axis, for t from −6 to 6.
fn lemons_volume() -> f64 {
    PI * (164.0 * 12.0 - 144.0 - 16.0 * (48.0 + 100.0 * libm::asin(0.6)))
}

/// The lengths of `edges` but those that are points, least first.
fn lengths(edges: &[EdgeDescription]) -> Vec<f64> {
    let mut lengths: Vec<f64> = edges.iter().map(|edge| edge.length).collect();
    lengths.retain(|&length| length > 0.0);
    lengths.sort_by(f64::total_cmp);
    lengths
}

#[test]
fn a_wall_is_cut_near_its_sharp_point_and_nothing_else_of_its_solid_moves() {
    // By hand, for a cone r 5 and 12 high, 13 along its slope: `s` from its point, it's
    // 2π·5s/13 round, and has 5πs²/13 of area to there. It's cut where it's four of the least
    // round, so 1/2 for a quarter of it, or half way to its base if that's nearer its point. How
    // long it is round is told by 360 straight steps, 1.3e-5 short of the circle.
    let [r, slope] = [5.0, 13.0];
    let round = |s: f64| 2.0 * PI * r * s / slope;
    let upside_down = Primitive::Cone {
        radius1: 0.0,
        radius2: 5.0,
        height: 12.0,
    };
    for (what, shape, within) in [
        ("a cone", cone(5.0, 0.0, 12.0), 1e-9),
        (
            "a moved cone",
            moved(&cone(5.0, 0.0, 12.0), [7.0, -5.0, 11.0]),
            1e-9,
        ),
        ("one upside down", make(&upside_down).unwrap(), 1e-9),
        (
            "a circle lofted to a point",
            test_ops::elliptic_cone(5.0, 5.0, [0.0, 0.0, 12.0]).unwrap(),
            1e-6,
        ),
    ] {
        for (least, s, near) in [(0.5, 13.0 / (5.0 * PI), 3e-5), (5.0, 6.5, within)] {
            let what = format!("{what}, {least}");
            let cut = cut_up(&what, &shape, least, within);
            assert_eq!(cut.faces.len(), 1, "{what}");
            let mut areas: Vec<_> = cut.faces.values().flatten().map(|f| f.area).collect();
            areas.sort_by(f64::total_cmp);
            assert_eq!(areas.len(), 5, "{what}");
            for quarter in &areas[..4] {
                assert_close(&what, *quarter, PI * r * s * s / slope / 4.0, near);
            }
            // The line where it closes on itself, in two; and four arcs and three lines more.
            let seams: Vec<_> = cut.edges.values().map(|e| lengths(e)).collect();
            let seams: Vec<_> = seams.into_iter().filter(|e| !e.is_empty()).collect();
            assert_eq!(seams.len(), 1, "{what}: {:?}", cut.edges);
            for (is, by_hand) in seams[0].iter().zip([s.min(slope - s), s.max(slope - s)]) {
                assert_close(&what, *is, by_hand, near);
            }
            let mut by_hand = [[round(s) / 4.0; 4].as_slice(), &[s; 3]].concat();
            by_hand.sort_by(f64::total_cmp);
            let made = lengths(&cut.made);
            assert_eq!(made.len(), 7, "{what}: {made:?}");
            for (is, by_hand) in made.iter().zip(by_hand) {
                assert_close(&what, *is, by_hand, near);
            }
        }
    }
    // Two points on one wall: with a least of 3, a third of the way from each, so a third is left
    // between. By hand, along its arc r 10 from −θ to θ, sin θ = 0.6, a third is 20θ/3 long, and
    // there it's 2π·(10·cos(θ/3) − 8) round.
    let third = libm::asin(0.6) / 3.0;
    let round = 2.0 * PI * (10.0 * libm::cos(third) - 8.0);
    let mut by_hand = [[round / 4.0; 8].as_slice(), &[20.0 * third; 6]].concat();
    by_hand.sort_by(f64::total_cmp);
    for side in [-1.0, 1.0] {
        for least in [LEAST, 3.0] {
            let what = format!("a lemon at {side}, {least}");
            let cut = cut_up(&what, &lemon(side), least, 1e-9);
            let pieces: Vec<_> = cut.faces.values().map(Vec::len).collect();
            let made = lengths(&cut.made);
            assert_eq!((pieces, made.len()), (vec![9], 14), "{what}");
            if least > LEAST {
                for (is, by_hand) in made.iter().zip(&by_hand) {
                    assert_close(&what, *is, *by_hand, 1e-9);
                }
            }
        }
    }
    // One inside a block.
    let block = pointed_hollow();
    let cut = cut_up("a pointed hollow", &block, LEAST, 1e-9);
    let pieces: Vec<_> = cut.faces.values().map(Vec::len).collect();
    assert_eq!((pieces, lengths(&cut.made).len()), (vec![5], 7));
}

/// A block 20 × 20 × 20 with a cone r 5 and 12 high hollowed out inside it.
fn pointed_hollow() -> Shape {
    let block = make_box(20.0, 20.0, 20.0).unwrap();
    cut(&block, &moved(&cone(5.0, 0.0, 12.0), [10.0, 10.0, 4.0]))
}

/// The angle a wall from an ellipse about the origin, `a` along x and `b` along y, to `tip` takes
/// round its point, laid flat, in degrees: the angles between lines to it, added up.
fn laid_flat(a: f64, b: f64, tip: [f64; 3]) -> f64 {
    const STEPS: u32 = 7200;
    let line = |step: u32| {
        let turned = 2.0 * PI * f64::from(step) / f64::from(STEPS);
        sub([a * libm::cos(turned), b * libm::sin(turned), 0.0], tip)
    };
    let angle = |step| {
        let (p, q) = (line(step), line(step + 1));
        libm::atan2(norm(cross(p, q)), dot(p, q))
    };
    (0..STEPS).map(angle).sum::<f64>().to_degrees()
}

#[test]
fn a_wall_is_cut_only_where_four_even_triangles_dont_fit_round_its_point() {
    // Read from the shape alone, so a cone and a wall of any other shape are told alike.
    for (what, a, b, tip) in [
        ("a cone of 239.9°", 5.0, 5.0, [0.0, 0.0, 5.5944]),
        ("a cone of 240.1°", 5.0, 5.0, [0.0, 0.0, 5.5860]),
        ("a flat ellipse", 10.0, 2.0, [0.0, 0.0, 6.7]),
        ("a flat ellipse, blunter", 10.0, 2.0, [0.0, 0.0, 6.4]),
        ("leaning", 5.0, 5.0, [4.0, 0.0, 4.4]),
        ("leaning, blunter", 5.0, 5.0, [4.0, 0.0, 4.1]),
    ] {
        let angle = laid_flat(a, b, tip);
        assert!((angle - FOUR).abs() < 5.0, "{what}: {angle}");
        let mut shapes = vec![test_ops::elliptic_cone(a, b, tip).unwrap()];
        if tip[0] == 0.0 && a == b {
            assert_close(what, angle, 360.0 * a / libm::hypot(a, tip[2]), 1e-6);
            shapes.push(cone(a, 0.0, tip[2]));
        }
        for shape in shapes {
            let cut = cut_up(what, &shape, LEAST, 1e-6);
            let pieces: Vec<_> = cut.faces.values().map(Vec::len).collect();
            let by_hand = if angle < FOUR { vec![5] } else { vec![] };
            assert_eq!(pieces, by_hand, "{what}: {angle}");
        }
    }
}

#[test]
fn a_solid_without_a_whole_torus_or_a_sharp_point_is_given_as_it_is() {
    let sphere = make(&Primitive::Sphere { radius: 5.0 }).unwrap();
    let blunt = Primitive::Cone {
        radius1: 5.0,
        radius2: 0.001,
        height: 12.0,
    };
    for (what, shape, faces, edges) in [
        ("a cube", cube(10.0), 6, 12),
        ("a cylinder", cylinder(5.0, 20.0), 3, 3),
        // Its poles are points it goes all the way round, and smooth.
        ("a sphere", sphere, 1, 3),
        ("a cone cut off", make(&blunt).unwrap(), 3, 3),
    ] {
        let of = test_ops::cut_for_mesher(&shape, LEAST).unwrap();
        assert_eq!(of.faces, (1..=faces).collect::<Vec<u32>>(), "{what}");
        assert_eq!(of.edges, (1..=edges).collect::<Vec<u32>>(), "{what}");
    }
}

#[test]
fn a_wall_is_left_whole_where_the_cut_near_its_point_would_cut_another_faces_edge() {
    // A cone r 5 and 12 high, slotted through 1 mm wide along y from 7.5 to 8.5 up. By hand, the
    // slot's between 3.79 and 4.88 mm from the point along the slope, so a circle 4.3 from it
    // crosses it, 2π·5·4.3/13 round: four of 2.598.
    let slot = moved(&make_box(1.0, 20.0, 1.0).unwrap(), [-0.5, -10.0, 7.5]);
    let slotted = cut(&cone(5.0, 0.0, 12.0), &slot);
    let was = describe_whole(&slotted).unwrap();
    let of = test_ops::cut_for_mesher(&slotted, 2.598).unwrap();
    assert_eq!(of.faces, (1..=was.faces.len() as u32).collect::<Vec<_>>());
    assert_eq!(of.edges, (1..=was.edges.len() as u32).collect::<Vec<_>>());
    // Nearer the point than the slot, it's cut.
    let cut = cut_up("a slotted cone", &slotted, LEAST, 1e-9);
    let pieces: Vec<_> = cut.faces.values().map(Vec::len).collect();
    assert_eq!(pieces, [5]);
}

#[test]
fn a_wall_round_a_sharp_point_is_meshed_as_the_one_face_it_is_at_any_size() {
    // Where only two even triangles have room round a point, Gmsh makes two with the same three
    // corners, and refuses its own skin: at 1.36 mm, twice its automatic size, for the first of
    // these, and at every size for the second (docs/study/simulation-mesher.md, section 2).
    let leaning = |a, b, tip| test_ops::elliptic_cone(a, b, tip).unwrap();
    for (what, shape, volume_by_hand, all) in [
        (
            "a cone",
            cone(5.0, 0.0, 12.0),
            100.0 * PI,
            [0.68, 1.36, 2.04, 5.0],
        ),
        (
            "a needle",
            cone(2.0, 0.0, 40.0),
            160.0 / 3.0 * PI,
            [0.55, 1.1, 2.2, 4.4],
        ),
        (
            "a circle lofted to a point",
            leaning(5.0, 5.0, [0.0, 0.0, 12.0]),
            100.0 * PI,
            [0.68, 1.36, 2.04, 5.0],
        ),
        (
            "a leaning ellipse",
            leaning(6.0, 3.0, [3.0, 5.0, 12.0]),
            72.0 * PI,
            [0.61, 1.22, 1.83, 5.0],
        ),
        ("a lemon", lemon(1.0), lemons_volume(), [0.4, 0.8, 1.2, 3.0]),
        (
            "a pointed hollow",
            pointed_hollow(),
            8000.0 - 100.0 * PI,
            [2.0, 4.0, 6.0, 10.0],
        ),
    ] {
        let edges = describe_whole(&shape).unwrap().edges;
        let point = |edge: &u32| edges[*edge as usize - 1].curve == EdgeCurve::Degenerated;
        for size in all {
            let what = format!("{what} at {size}");
            let made = made(&shape, sizes(size, size / 5.0)).unwrap();
            assert_on_their_own(&what, &shape, &made, 10);
            let sound = checked(&shape, made).unwrap_or_else(|e| panic!("{what}: {e:?}"));
            assert!(!pieces(&sound).keys().any(point), "{what}");
            assert_close(&what, volume(sound.mesh()), volume_by_hand, 2e-3);
        }
    }
}

#[test]
fn a_face_that_isnt_cut_as_it_should_be_is_refused_and_not_tried_as_it_is() {
    // A ring and a needle 3e-7 mm through: OCCT takes two points within 1e-7 of each other's
    // reach for one, so the four corners a cut makes round either run together.
    let words = "the mesher needs a whole torus, or a wall round a sharp point, cut before it can \
                 mesh it, and OCCT couldn't cut one";
    for (what, shape) in [
        ("a ring", torus(10.0, 1.5e-7)),
        ("a needle", cone(1.5e-7, 0.0, 10.0)),
    ] {
        let wall = 1 + describe_whole(&shape)
            .unwrap()
            .faces
            .iter()
            .position(|face| !matches!(face.surface, Surface::Plane { .. }))
            .unwrap() as u32;
        let of = test_ops::cut_for_mesher(&shape, LEAST).unwrap();
        assert_eq!(of.uncut, [wall], "{what}");
        let cause = words.to_owned();
        let faces = vec![wall];
        let refused = made(&shape, sizes(3.0, 0.6)).unwrap_err();
        assert_eq!(refused, NoMesh::Uncut(Unsound { cause, faces }), "{what}");
    }
}

#[test]
fn a_whole_torus_is_meshed_as_the_one_face_it_is() {
    // Gmsh can't mesh a face that's a torus all the way round both ways, so it's given one cut
    // in four. The mesh is of the solid as it was: every facet on its one face, and pieces on its
    // two edges alone, where it was given eight. Those two are where the torus's own coordinates
    // begin, and `describe` has them as edges of it too. In place, where a move put it, and swept
    // round from half way round its ring, where its own edges are.
    for (what, shape, volume_by_hand) in [
        ("a torus", torus(10.0, 3.0), 180.0),
        (
            "a moved torus",
            moved(&torus(10.0, 3.0), [7.0, -5.0, 11.0]),
            180.0,
        ),
        ("a swept torus", far_side_torus(), 160.0),
    ] {
        let edges = describe_whole(&shape).unwrap().edges;
        assert_eq!(edges.len(), 2, "{what}");
        let made = made(&shape, sizes(3.0, 0.6)).unwrap();
        assert!(made.facets.iter().all(|(_, f)| f.face == 1), "{what}");
        assert_on_their_own(what, &shape, &made, 1);
        let sound = checked(&shape, made).unwrap();
        // Its own two edges, the circle round the tube at 12 a turn.
        let pieces = pieces(&sound);
        assert_eq!(pieces.keys().copied().collect::<Vec<_>>(), [1, 2], "{what}");
        for (edge, count) in &pieces {
            if edges[*edge as usize - 1].length < 19.0 {
                assert_eq!(*count, 12, "{what}");
            }
        }
        // 2π²Rr², less what 12 curved pieces a turn cut short of the tube and of the ring.
        assert_close(what, volume(sound.mesh()), volume_by_hand * PI * PI, 5e-4);
    }
}

/// The circle r 2 at (−20, 0, 0) swept round the circle r 20, whose own start is half way round
/// from there (docs/ports/sweep.md, S8c).
fn far_side_torus() -> Shape {
    let disc = face(SketchPlane::Xy, vec![circle([-20.0, 0.0], 2.0)], Vec::new());
    let round = path(SketchPlane::Xz, vec![circle([0.0, 0.0], 20.0)]);
    let swept = sweep_along(&disc, &round, SweepOrientation::Follow, 20.0 * PI);
    swept.unwrap().shape
}

#[test]
fn a_face_the_mesher_gets_wrong_is_made_again() {
    // The square 4 with a hole r 0.5 in it, swept a quarter round the circle r 20, at 6.25 mm: of
    // some 300 bodies at five sizes each the only mesh that needs a face's edges cut in two before
    // the face is right (docs/study/simulation-mesher.md, section 2).
    let hole = reversed(vec![circle([1.0, 0.0], 0.5)]);
    let square = super::sweep_curves::rectangle(-2.0, -2.0, 4.0, 4.0);
    let square = face(SketchPlane::Xy, square, vec![hole]);
    let swept = sweep_along(
        &square,
        &quarter_toward_minus_x(20.0),
        SweepOrientation::Follow,
        0.0,
    );
    let sound = meshed(&swept.unwrap().shape, sizes(6.249608, 1.249922)).unwrap();
    // By Pappus: 16 x 20 less the hole's pi/4 x 21, by pi/2. An edge of 6.25 mm left straight on
    // the wall r 22 is 0.22 mm off it, two thirds of that over its length, by the wall's 44 pi.
    let by_hand = (320.0 - 5.25 * PI) * FRAC_PI_2;
    assert_close("volume", volume(sound.mesh()), by_hand, 0.045);
}

#[test]
fn a_face_the_mesher_never_gets_right_is_refused_and_not_tried_for_good() {
    // The circle r 3 swept a quarter turn about an axis 3 from its centre, which it touches: its
    // wall is nothing wide there, and no cutting of its edges makes it right. Gmsh leaves it with
    // no triangles and says nothing, so it's the worker that has to see it before the volume.
    let disc = face(SketchPlane::Xy, vec![circle([0.0, 0.0], 3.0)], Vec::new());
    let swept = sweep_along(
        &disc,
        &quarter_toward_minus_x(3.0),
        SweepOrientation::Follow,
        0.0,
    );
    let swept = swept.unwrap().shape;
    // And a rod 0.5 mm across, of elements nine times as wide as it is.
    let rod = cylinder(0.25, 500.0);
    for (what, shape, size) in [("the sweep", &swept, 2.043), ("the rod", &rod, 4.485112)] {
        let wall = numbered(shape, |face| !matches!(face.surface, Surface::Plane { .. }));
        let cause =
            "the mesher couldn't mesh it: it couldn't get the triangles right on every face";
        let refused = unsound(shape, sizes(size, size / 5.0));
        assert_eq!(refused, (cause.to_owned(), vec![wall]), "{what}");
    }
}

/// The quarter arc of radius `r` on XZ from the origin, rising and turning toward −x about
/// `(−r, 0, 0)`, to `(−r, 0, r)`.
fn quarter_toward_minus_x(r: f64) -> SweepPath {
    path(
        SketchPlane::Xz,
        vec![arc([-r, 0.0], r, 0.0, FRAC_PI_2, [0.0, 0.0], [-r, r])],
    )
}

#[test]
fn a_hollow_torus_in_a_block_keeps_every_faces_number() {
    let shape = hollowed_block();
    let faces = describe_whole(&shape).unwrap().faces;
    assert_eq!(faces.len(), 7);
    let made = made(&shape, sizes(5.0, 1.0)).unwrap();
    assert_on_their_own("the block", &shape, &made, 1);
    for (_, facet) in &made.facets {
        let on_the_ring = facet.nodes.iter().all(|&node| {
            let [x, y, z] = made.nodes[node as usize];
            let out = libm::hypot(x - 20.0, y - 20.0) - 10.0;
            (libm::hypot(out, z - 10.0) - 3.0).abs() < 1e-7
        });
        let torus = matches!(
            faces[facet.face as usize - 1].surface,
            Surface::Torus { .. }
        );
        assert_eq!(on_the_ring, torus, "{facet:?}");
    }
    let sound = checked(&shape, made).unwrap();
    let by_hand = 40.0 * 40.0 * 20.0 - 180.0 * PI * PI;
    assert_close("the block", volume(sound.mesh()), by_hand, 1e-4);
}

// ---- What can't be meshed ---------------------------------------------------------------

/// Why there's no mesh of `shape` at `size`, the mesher being at fault.
fn unsound(shape: &Shape, sizes: Sizes) -> (String, Vec<u32>) {
    match meshed(shape, sizes) {
        Err(NoMesh::Unsound(unsound)) => (unsound.cause, unsound.faces),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_solid_whose_skin_isnt_closed_is_said_to_have_no_mesh() {
    // A box with a face left out: Gmsh meshes the five it has, leaves the inside empty, and
    // reports nothing, so no face is at fault.
    let open = test_ops::open_box().unwrap();
    let words = "the mesher couldn't mesh it, and didn't say why";
    assert_eq!(
        unsound(&open, sizes(5.0, 1.0)),
        (words.to_owned(), Vec::new())
    );
}

/// The circle r 2 swept up 20, round an arc r 10 through 270°, and back 9 through itself
/// (docs/ports/sweep.md, S23): valid as OCCT judges it, with facets that cross.
fn sweep_through_itself() -> Shape {
    let along = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 20.0]),
            arc(
                [10.0, 20.0],
                10.0,
                PI,
                -FRAC_PI_2,
                [0.0, 20.0],
                [10.0, 10.0],
            ),
            line([10.0, 10.0], [1.0, 10.0]),
        ],
    );
    let disc = face(SketchPlane::Xy, vec![circle([0.0, 0.0], 2.0)], Vec::new());
    sweep_along(&disc, &along, SweepOrientation::Follow, 0.0)
        .unwrap()
        .shape
}

/// The number of the face of `shape` that `is` holds for alone.
fn numbered(shape: &Shape, is: impl Fn(&FaceDescription) -> bool) -> u32 {
    let faces = describe_whole(shape).unwrap().faces;
    let numbers: Vec<_> = (1..).zip(&faces).filter(|(_, face)| is(face)).collect();
    assert_eq!(numbers.len(), 1, "{numbers:?}");
    numbers[0].0
}

#[test]
fn a_solid_that_runs_through_itself_is_refused_naming_the_faces_that_cross() {
    // By hand, the last leg's wall and end, 1 to 10 along x at a height of 10, cross the first
    // leg's wall alone. Beside a cone, whose wall is meshed in parts, the faces' own numbers
    // aren't the ones Gmsh has them by, and it's still these three.
    let alone = sweep_through_itself();
    let beside = moved(&cone(3.0, 0.0, 12.0), [-4.0, 0.0, 0.0]);
    let beside = boolean(BooleanOp::Fuse, &beside, &alone).unwrap().shape;
    for (what, shape) in [("alone", &alone), ("beside a cone", &beside)] {
        let wall = |along: [f64; 3]| {
            numbered(shape, |face| match &face.surface {
                Surface::Cylinder { axis, .. } => norm(cross(axis.direction, along)) < 1e-9,
                _ => false,
            })
        };
        let end = numbered(shape, |face| {
            let end = [1.0, 0.0, 10.0];
            norm(sub(face.centroid, end)) < 1e-6
        });
        let first = wall([0.0, 0.0, 1.0]);
        let last = [wall([1.0, 0.0, 0.0]), end];
        for size in [1.0, 2.0, 5.0] {
            let (cause, at_fault) = unsound(shape, sizes(size, size / 5.0));
            let said = format!("{what} at {size}: {at_fault:?}, {cause}");
            assert!(cause.contains("intersect"), "{said}");
            assert!(at_fault.contains(&first), "{said}");
            let others: Vec<_> = at_fault.iter().filter(|&&face| face != first).collect();
            assert!(!others.is_empty(), "{said}");
            assert!(others.iter().all(|face| last.contains(face)), "{said}");
        }
    }
}

/// The error for `shape` at `sizes`, where it's no fault of the mesh's.
fn failed(shape: &ShapeData, sizes: Sizes) -> silico_core::Error {
    match mesher().mesh(shape, sizes, STUDY, &|_| ()) {
        Err(NoMesh::Failed(error)) => error,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_size_far_too_small_is_refused_before_anything_is_meshed() {
    // A 10 mm cube's edges are 120 mm in all, so at 10 nm they alone are 12 million pieces.
    // Meshed until it was counted, it would take a gigabyte for each million nodes.
    let error = failed(&data(&cube(10.0)), sizes(0.00001, 0.00001));
    let message = error.message();
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{message}");
    let start = "y0000001 \"Bracket under load\": at 0.00001 mm the mesh would have more than 1";
    assert!(message.starts_with(start), "{message}");
    let end = " nodes, and a study's may have 1,000,000";
    assert!(message.ends_with(end), "{message}");
}

#[test]
fn what_isnt_one_solid_is_refused_as_the_kernel_refuses_it() {
    let mut torn = to_brep(&cube(10.0)).unwrap();
    let last = torn.len() - 1;
    torn[last] ^= 1;
    let two = [[0.0; 3], [30.0, 0.0, 0.0]].map(|at| moved(&cube(10.0), at));
    let two = boolean(BooleanOp::Fuse, &two[0], &two[1]).unwrap().shape;
    let not_one = "mesh each solid on its own, with nothing loose beside it";
    for (what, shape, words, parameter, suggestion) in [
        (
            "two cubes",
            data(&two),
            "a mesh is made of one solid, and the shape has 2",
            Some("shape"),
            Some(not_one),
        ),
        (
            "a cube and an edge",
            data(&test_ops::box_with_loose_edge().unwrap()),
            "a mesh is made of one solid and nothing else, and the shape has 1 and 1 edge and 2 \
             vertices in no solid",
            Some("shape"),
            Some(not_one),
        ),
        (
            "nothing",
            data(&test_ops::empty_shape().unwrap()),
            "a mesh is made of one solid, and the shape has 0",
            Some("shape"),
            Some(not_one),
        ),
        (
            "a B-rep cut about",
            ShapeData::unchecked(Blob::inline(torn)),
            "B-rep",
            None,
            None,
        ),
    ] {
        let error = failed(&shape, sizes(5.0, 1.0));
        let said = format!("{} {:?}", error.message(), error.cause());
        assert!(said.contains(words), "{what}: {said}");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{what}: {said}");
        if parameter.is_some() {
            assert_eq!(error.parameter(), parameter, "{what}");
            assert_eq!(error.suggestion(), suggestion, "{what}");
        }
    }
}

// ---- Stopped ----------------------------------------------------------------------------

/// A mesh that takes more than a minute: a 100 mm cube at 2 mm, close to a million nodes.
fn long() -> (ShapeData, Sizes) {
    (data(&cube(100.0)), sizes(2.0, 0.4))
}

#[test]
fn a_mesh_that_takes_too_long_is_stopped_at_its_time() {
    let (shape, sizes) = long();
    let mesher = mesher().within(Duration::from_secs(10));
    let Err(NoMesh::Failed(error)) = mesher.mesh(&shape, sizes, STUDY, &|_| ()) else {
        panic!("meshed");
    };
    assert_eq!(error.code(), ErrorCode::WorkerTimeout, "{error}");
    assert_eq!(
        error.message(),
        "y0000001 \"Bracket under load\": the mesher hadn't finished a mesh at 2 mm after 10 s, \
         and was stopped"
    );
    assert_eq!(
        error.suggestion(),
        Some("try a smaller or a larger mesh.size; if neither does it, simplify the body")
    );
}

#[test]
fn a_mesh_its_caller_stops_ends_then_and_not_before() {
    // As it starts, and 2 s into it: killed before it's read the request, or as it was meshing it,
    // which is what a system short of memory does too, so it's told so.
    let at_once = |stop: StopMesh| stop();
    let later = |stop: StopMesh| {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            stop();
        });
    };
    let (shape, sizes) = long();
    let ways: [(&dyn Fn(StopMesh), Duration); 2] =
        [(&at_once, Duration::ZERO), (&later, Duration::from_secs(2))];
    for (started, after) in ways {
        let began = Instant::now();
        let Err(NoMesh::Failed(error)) = mesher().mesh(&shape, sizes, STUDY, started) else {
            panic!("meshed");
        };
        let took = began.elapsed();
        assert!(
            took >= after && took < after + Duration::from_secs(20),
            "{took:?}"
        );
        let cause = error.cause().unwrap();
        assert!(cause.contains("signal 9 (SIGKILL)"), "{error}");
        if after > Duration::ZERO {
            assert_eq!(error.code(), ErrorCode::ResourceExhausted, "{error}");
        }
    }
}

#[test]
#[cfg(target_os = "linux")] // macOS refuses a process no memory by a limit
fn a_mesher_refused_memory_says_so_and_not_that_the_body_is_at_fault() {
    use silico_core::mesh_worker::MeshWorkers;

    // 300 MB of addresses: enough to start and to mesh a cube of a thousand nodes, and not for
    // 700,000.
    let short = format!("ulimit -v 300000\nexec '{WORKER}' \"$@\"");
    let short = super::scripts::script("mesher-short-of-memory", &short);
    let mesher = MeshWorkers::at(&short).unwrap();
    let small = data(&cube(10.0));
    assert!(mesher.mesh(&small, sizes(3.0, 0.6), STUDY, &|_| ()).is_ok());
    let (shape, sizes) = long();
    match mesher.mesh(&shape, sizes, STUDY, &|_| ()) {
        Err(NoMesh::Failed(error)) => assert_eq!(
            error.message(),
            "y0000001 \"Bracket under load\": the mesher ran out of memory",
            "{error}"
        ),
        Err(blamed) => panic!("{blamed:?}"),
        Ok(mesh) => panic!("meshed, with {} nodes", mesh.nodes.len()),
    }
}

// ---- The same mesh ----------------------------------------------------------------------

fn worker() -> Worker {
    Worker::spawn_as(Path::new(WORKER), WorkerKind::Mesh).unwrap()
}

fn asked(shape: &Shape, size: f64) -> Op {
    Op::MeshSolid(Box::new(MeshSolid {
        shape: data(shape),
        size,
        least: size / 5.0,
        per_turn: 12,
        growth: 0.3,
    }))
}

fn answer(worker: &mut Worker, op: Op) -> SolidMesh {
    match worker.call(Generation(1), op, WAIT).unwrap() {
        Reply::SolidMeshed(mesh) => *mesh,
        other => panic!("{other:?}"),
    }
}

/// A mesh's every number, to the bit.
fn hashed(mesh: &SolidMesh) -> String {
    let mut hash = Sha256::new();
    for x in mesh.nodes.iter().flatten() {
        hash.update(x.to_bits().to_le_bytes());
    }
    let facets = mesh.facets.iter().map(|f| (f.face, f.nodes.to_vec()));
    let pieces = mesh.pieces.iter().map(|p| (p.edge, p.nodes.to_vec()));
    let elements = mesh.elements.iter().map(|e| (0, e.to_vec()));
    for (of, nodes) in elements.chain(facets).chain(pieces) {
        for number in std::iter::once(of).chain(nodes) {
            hash.update(number.to_le_bytes());
        }
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_mesh_is_the_same_in_any_worker_and_after_any_other() {
    // Gmsh keeps its settings, its models, and its random numbers' place for the life of a
    // process. A torus among them, so what the cut leaves is nothing too.
    let shapes = [cylinder(5.0, 20.0), torus(10.0, 3.0), cube(10.0)];
    let mut one = worker();
    let first = shapes.each_ref().map(|s| answer(&mut one, asked(s, 3.0)));
    for (shape, first) in shapes.iter().zip(&first).rev() {
        assert_eq!(&answer(&mut one, asked(shape, 3.0)), first, "again");
        assert_eq!(&answer(&mut worker(), asked(shape, 3.0)), first, "anew");
    }
    // One refused for its size, before Gmsh is asked, leaves nothing either. (One stopped once it
    // was, in the worker's own tests.)
    let refused = one.call(Generation(1), asked(&cube(10.0), 1e-5), WAIT);
    assert_eq!(refused.unwrap_err().code(), ErrorCode::InvalidInput);
    assert_eq!(answer(&mut one, asked(&shapes[0], 3.0)), first[0]);
}

#[test]
fn a_mesh_held_to_the_bit_is_a_sound_one() {
    // The goldens below that no other test here meshes at their size.
    for (what, shape, size, by_hand) in [
        ("a swept torus", far_side_torus(), 1.2, 160.0 * PI),
        ("a helix on a rod", helix_on_a_rod(), 1.388_72, 852.5),
    ] {
        let made = made(&shape, sizes(size, size / 5.0)).unwrap();
        assert_on_their_own(what, &shape, &made, 4);
        let sound = checked(&shape, made).unwrap();
        assert_close(what, volume(sound.mesh()), by_hand * PI, 5e-4);
    }
}

#[test]
fn a_mesh_is_the_same_to_the_bit_on_every_platform() {
    // The goldens: the same on macOS arm64 and Linux x86-64, as this build makes them. A change
    // to Gmsh, to the recipe, or to a setting changes them, and every study's results with them.
    let goldens = [
        ("a cylinder", cylinder(5.0, 20.0), 3.0, CYLINDER),
        ("a torus", torus(10.0, 3.0), 3.0, TORUS),
        ("a cone", cone(5.0, 0.0, 12.0), 1.36, CONE),
        ("a swept torus", far_side_torus(), 1.2, SWEPT_TORUS),
        ("a helix on a rod", helix_on_a_rod(), 1.388_72, HELIX),
        ("NIST's CTC 01", ctc_01(), 48.931_8, CTC_01),
    ];
    let is = goldens.each_ref().map(|(what, shape, size, _)| {
        let mesh = answer(&mut worker(), asked(shape, *size));
        format!("{what} {}", hashed(&mesh))
    });
    assert_eq!(
        is,
        goldens.map(|(what, _, _, sha256)| format!("{what} {sha256}"))
    );
}

const CYLINDER: &str = "7cd8ce77eec3263f19ddacdde80b8d21bf39d50927450a8c2afc8057abe0e158";
const TORUS: &str = "a115c129336833d8430d51134828332b39522e5edfa5518e7a5413f18f828ef0";
const CONE: &str = "0c352ac78e46125fffab95a3dc29e9f4dffbe18cb75306597f57b117037d0fcc";
const SWEPT_TORUS: &str = "bfbe0ee33d858fb03d35e10bbc72896da08978ff3d7c7f1087c1345febd949d2";
const HELIX: &str = "b11b48189ed90d43f0aecccff320669cda4cc5086241a80ae16fb02edf62a931";
const CTC_01: &str = "1b8badd1f994bc6755cc88c444748dcbeb3c3ac92b2828ee31c2d224f35b55ca";

/// `helices.x0000016` of tests/oracle/helices.silico: a square 1 mm across swept two and a half
/// turns about a rod of radius 10, against it. The study's two platforms gave it other meshes, by
/// a size a last bit apart (docs/study/simulation-mesher.md, section 3). Its automatic size, to
/// the nanometre, is the 1.38872 mm above.
fn helix_on_a_rod() -> Shape {
    let square = make_faces(&rectangle(10.0, 0.0, 11.0, 1.0)).unwrap();
    let thread = helix(&square.shape, &Z, 2.0, 2, 0.5, Hand::Right, false).unwrap();
    let rod = cylinder(10.0, 8.0);
    let whole = boolean(BooleanOp::Fuse, &rod, &thread.shape).unwrap().shape;
    // By hand, as the oracle's own note has them: 852.5 pi mm3, and so 1.38872 mm.
    assert_close(
        "the rod and its helix",
        summarize(&whole).unwrap().volume,
        852.5 * PI,
        1e-5,
    );
    whole
}

// ---- The worker -------------------------------------------------------------------------

#[test]
fn it_answers_for_a_solids_mesh_alone_and_no_other_worker_does() {
    let mut mesher = worker();
    let cube_op = Op::MakePrimitive(Primitive::Box {
        dx: 1.0,
        dy: 1.0,
        dz: 1.0,
    });
    let error = mesher.call(Generation(1), cube_op, WAIT).unwrap_err();
    let other = "is answered by another kind of worker, not this one";
    assert!(error.cause().unwrap().contains(other), "{error}");
    // It goes on.
    answer(&mut mesher, asked(&cube(10.0), 5.0));
    let kernel = Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker"));
    let error = Worker::spawn(kernel)
        .unwrap()
        .call(Generation(1), asked(&cube(10.0), 5.0), WAIT)
        .unwrap_err();
    assert_eq!(
        error.cause(),
        Some(format!("MeshSolid {other}").as_str()),
        "{error}"
    );
}

#[test]
fn it_refuses_sizes_no_mesh_can_have_itself() {
    // The core checks them before it asks; this asks without it.
    let mut worker = worker();
    let Op::MeshSolid(sound) = asked(&cube(10.0), 5.0) else {
        unreachable!()
    };
    let wrong = |change: fn(&mut MeshSolid)| {
        let mut request = sound.clone();
        change(&mut request);
        request
    };
    for (parameter, request) in [
        ("size", wrong(|m| m.size = 0.0)),
        ("least", wrong(|m| m.least = m.size * 2.0)),
        ("per_turn", wrong(|m| m.per_turn = 2)),
        ("growth", wrong(|m| m.growth = 0.0)),
    ] {
        let error = worker
            .call(Generation(1), Op::MeshSolid(request), WAIT)
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error}");
        assert_eq!(error.parameter(), Some(parameter), "{error}");
    }
}

#[test]
fn it_alone_carries_gmsh_and_carries_none_of_steps_toolkits() {
    let holds = |exe: &str, words: &str| {
        let bytes = std::fs::read(exe).unwrap();
        bytes.windows(words.len()).any(|w| w == words.as_bytes())
    };
    // What Gmsh says, as its library alone has it.
    let gmsh = "Impossible to mesh periodic surface";
    assert!(holds(WORKER, gmsh));
    for other in [
        env!("CARGO_BIN_EXE_silico-kernel-worker"),
        env!("CARGO_BIN_EXE_silico-step-worker"),
    ] {
        assert!(!holds(other, gmsh), "{other} carries Gmsh");
    }
    for lib in ["libTKDESTEP", "libTKXSBase", "libTKXCAF", "libTKDEIGES"] {
        assert!(!holds(WORKER, lib), "the mesh worker links {lib}");
    }
}

#[test]
fn it_imports_no_platform_math() {
    // As every executable linking OCCT.
    imports::assert_imports_no_platform_math(Path::new(WORKER));
}
