//! The nearest face to each of a list of lines (`silico_kernel::nearest_faces`,
//! `Op::NearestFaces`; docs/design/bolted-joints.md, sections 4.3 and 5): how far a bolted
//! joint's plates reach about their screws. A plane, another hole's wall, a line at an angle to
//! its face, one nearest past its end, faces as near, faces left out, a face that's neither a
//! plane nor a cylinder, and each refusal, on the bridge and through a worker. Every expected
//! value is by hand.

use super::bolted_parts::{Part, cone};
use super::cube_elements::cube;
use crate::wait::WAIT;

use std::f64::consts::{FRAC_PI_4, PI, TAU};
use std::path::Path;

use silico_core::ErrorCode;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{Blob, Kernel, KernelRequest, KernelWorker, ShapeData};
use silico_core::pool::Outcome;
use silico_core::worker::Worker;
use silico_kernel::{
    LoftPart, Primitive, Shape, describe_whole, distance, loft, make, make_faces, nearest_faces,
    revolution, to_brep, translate,
};
use silico_protocol::vec3::{norm, sub};
use silico_protocol::{
    Axis, AxisLine, Curve, ElementRef, FaceDescription, FaceFrame, FaceRegions, Generation,
    Nearest, Op, Refusal, Region, Reply, SketchPlane, Surface,
};

fn line(from: [f64; 3], to: [f64; 3], except: &[u32]) -> AxisLine {
    AxisLine {
        from,
        to,
        except: except.to_vec(),
    }
}

/// The nearest face of `shape` to one line.
fn nearest(shape: &Shape, line: AxisLine) -> Nearest {
    let answers = nearest_faces(shape, &[line]).unwrap();
    assert_eq!(answers.len(), 1);
    answers[0].unwrap()
}

#[track_caller]
fn assert_near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 1e-9, "{what}: {got} against {want}");
}

#[track_caller]
fn assert_at(got: [f64; 3], want: [f64; 3]) {
    let off = (0..3).map(|i| (got[i] - want[i]).abs()).fold(0.0, f64::max);
    assert!(off < 1e-7, "{got:?} against {want:?}");
}

/// A plate 100 × 80 × 10, holes of radius 5 at (30, 40) and of radius 2 at (52, 40).
fn plate() -> Part {
    Part::block([0.0; 3], [100.0, 80.0, 10.0])
        .bored([30.0, 40.0], 5.0, -1.0, 11.0)
        .bored([52.0, 40.0], 2.0, -1.0, 11.0)
}

#[test]
fn a_holes_axis_is_nearest_a_side_or_another_holes_wall() {
    let plate = plate();
    let axis = |except: &[u32]| line([30.0, 40.0, 0.0], [30.0, 40.0, 10.0], except);
    let mut own = vec![
        plate.round([30.0, 40.0], 5.0),
        plate.flat(2, 0.0),
        plate.flat(2, 10.0),
    ];
    // The other hole's wall: 52 − 30 − 2 = 20 off, where the side x = 0 is 30.
    let its = plate.round([52.0, 40.0], 2.0);
    let found = nearest(&plate.shape, axis(&own));
    assert_eq!(found.face, its);
    assert_near(found.distance, 20.0, "the other hole's wall");
    assert_near(found.at[0], 50.0, "its x");
    assert_near(found.at[1], 40.0, "its y");
    // That left out, the side.
    own.push(its);
    let found = nearest(&plate.shape, axis(&own));
    assert_eq!(found.face, plate.flat(0, 0.0));
    assert_near(found.distance, 30.0, "the side x = 0");
    assert_near(found.at[0], 0.0, "on it");
    assert_near(found.at[1], 40.0, "level with the hole");
    // And none left out, its own wall, the line in it all along: 5.
    let found = nearest(&plate.shape, axis(&own[1..3]));
    assert_eq!(found.face, own[0]);
    assert_near(found.distance, 5.0, "its own wall");
}

#[test]
fn of_sides_as_near_it_s_the_first_by_number() {
    // Midway between two sides, 20 from each, their order by number and not by a last bit;
    // the least coordinates of the two would be y = 0's.
    let strip = Part::block([0.0; 3], [100.0, 40.0, 10.0]).bored([47.3, 20.0], 5.5, -1.0, 11.0);
    let own = [
        strip.round([47.3, 20.0], 5.5),
        strip.flat(2, 0.0),
        strip.flat(2, 10.0),
    ];
    let sides = [strip.flat(1, 0.0), strip.flat(1, 40.0)];
    let ask = |y: f64| nearest(&strip.shape, line([47.3, y, 0.0], [47.3, y, 10.0], &own));
    let found = ask(20.0);
    assert_eq!(found.face, sides[0].min(sides[1]));
    assert_near(found.distance, 20.0, "either side");
    // A tenth of a nanometre nearer one of them, and still as near to the nanometre; two
    // nanometres, and that one's the nearest.
    for y in [20.0 - 1e-7, 20.0 + 1e-7] {
        assert_eq!(ask(y).face, sides[0].min(sides[1]), "{y}");
    }
    assert_eq!(ask(20.0 - 2e-6).face, sides[0]);
    assert_eq!(ask(20.0 + 2e-6).face, sides[1]);
}

#[test]
fn of_a_lofts_sides_as_near_it_s_the_first_by_number() {
    // Squares 100, 84, and 100 across, 20 apart, joined smoothly: four sides, none of them
    // elementary, each 42 off the squares' axis at the middle one. However they're turned,
    // which changes the last bits of each side's box and of its distances, the first left is
    // named. The line goes farther up from the middle than down.
    for turn in [0.0, 0.3, 0.6, 1.1] {
        let square = |z: f64, half: f64| {
            let corner = |n: u32| {
                let angle = turn + FRAC_PI_4 + f64::from(n) * PI / 2.0;
                let far = half * 2f64.sqrt();
                [far * libm::cos(angle), far * libm::sin(angle)]
            };
            let sides = (0..4).map(|n| Curve::Line {
                start: corner(n),
                end: corner((n + 1) % 4),
            });
            let frame = FaceFrame {
                origin: [0.0, 0.0, z],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 1.0, 0.0],
            };
            let region = Region {
                outer: sides.collect(),
                holes: vec![],
            };
            let regions = FaceRegions {
                plane: SketchPlane::Face(frame),
                regions: vec![region],
            };
            make_faces(&regions).unwrap().shape
        };
        let squares = [square(-20.0, 50.0), square(0.0, 42.0), square(20.0, 50.0)];
        let squares = squares.each_ref().map(LoftPart::Face);
        let shape = loft(&squares, false, false).unwrap().shape;
        let faces = describe_whole(&shape).unwrap().faces;
        let is_end = |face: &FaceDescription| matches!(face.surface, Surface::Plane { .. });
        let numbered = (1u32..).zip(&faces);
        let (ends, sides): (Vec<_>, Vec<_>) = numbered.partition(|(_, face)| is_end(face));
        let [mut except, sides] = [ends, sides]
            .map(|of| -> Vec<u32> { of.into_iter().map(|(number, _)| number).collect() });
        assert_eq!((except.len(), sides.len()), (2, 4), "{faces:#?}");
        // Beside the squares' axis one side is nearest, by 5 or more, whichever is numbered
        // first: 42 − 15.
        let (cos, sin) = (libm::cos(turn), libm::sin(turn));
        for [x, y] in [[15.0, 10.0], [10.0, 15.0]] {
            for [right, up] in [[1.0, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]] {
                let [x, y]: [f64; 2] = [x * right, y * up];
                let [x, y] = [x * cos - y * sin, x * sin + y * cos];
                let found = nearest(&shape, line([x, y, -12.0], [x, y, 17.0], &except));
                let short = 27.0 - found.distance;
                assert!((-1e-6..=1e-3).contains(&short), "{turn} {x} {y}: {found:?}");
            }
        }
        for side in sides {
            let found = nearest(&shape, line([0.0, 0.0, -12.0], [0.0, 0.0, 17.0], &except));
            assert_eq!(found.face, side, "turned {turn}, but {except:?}");
            let short = 42.0 - found.distance;
            assert!((-1e-6..=1e-3).contains(&short), "{found:?}");
            except.push(side);
        }
    }
}

#[test]
fn a_line_at_an_angle_and_one_that_stops_short_are_nearest_at_their_ends() {
    let cube = cube(100.0);
    // Faces 5 and 6 are the bottom and the top; 1 is x = 0. Leaning away from x = 0 as it
    // rises, 10 from it at its foot, and more from every other.
    let leaning = line([10.0, 50.0, 40.0], [30.0, 50.0, 60.0], &[]);
    let found = nearest(&cube, leaning);
    assert_eq!(found.face, 1);
    assert_near(found.distance, 10.0, "at its foot");
    assert_at(found.at, [0.0, 50.0, 40.0]);

    // A post 40 across standing on a plate 10 thick, from x = 40. From the axis of a hole in
    // the plate at x = 20, whose ends are 0 and 5 up, its foot is 20 off and 5 up: √425.
    let post = Part::block([40.0, 0.0, 10.0], [40.0, 200.0, 40.0]);
    let body = Part::block([-100.0, 0.0, 0.0], [300.0, 200.0, 10.0]).and(&post.shape);
    // The hole's own faces: the plate's bottom, and its top, which the post parts in two.
    let level = [body.flats(2, 0.0), body.flats(2, 10.0)].concat();
    assert_eq!(level.len(), 3);
    let line = line([20.0, 90.0, 0.0], [20.0, 90.0, 5.0], &level);
    let found = nearest(&body.shape, line);
    assert_eq!(found.face, body.flat(0, 40.0));
    assert_near(found.distance, 20.615_528_128_088_304, "√425");
    assert_at(found.at, [40.0, 90.0, 10.0]);
}

#[test]
fn a_face_neither_flat_nor_a_cylinder_is_nearest_where_the_line_passes_it() {
    // A cube of 100 with a ball of radius 10 out of its middle. A line 25 beside the ball's
    // middle passes 15 from it at its own middle; the side x = 100 is 25 off.
    let ball = make(&Primitive::Sphere { radius: 10.0 }).unwrap();
    let ball = translate(&ball, [50.0; 3]).unwrap().shape;
    let hollow = Part::block([0.0; 3], [100.0; 3]).less(&ball);
    let round = hollow.face(|f| matches!(f.surface, Surface::Sphere { .. }));
    let line = line([75.0, 50.0, 30.0], [75.0, 50.0, 70.0], &[]);
    let found = nearest(&hollow.shape, line);
    assert_eq!(found.face, round);
    assert_near(found.distance, 15.0, "the ball");
    assert_at(found.at, [60.0, 50.0, 50.0]);
}

#[test]
fn a_line_that_leaves_out_every_face_has_none_and_the_others_are_answered() {
    let cube = cube(10.0);
    let through = |except: &[u32]| line([4.0, 5.0, 3.0], [4.0, 5.0, 7.0], except);
    let lines = [
        through(&[1, 2, 3, 4, 5, 6]),
        through(&[1]),
        through(&[]),
        // One left out twice, and out of order, is left out.
        through(&[6, 1, 3, 1, 5]),
    ];
    let found = nearest_faces(&cube, &lines).unwrap();
    assert_eq!(found[0], None);
    let of = |n: usize| found[n].map(|near| (near.face, near.distance));
    // 4 from x = 0; then 3 from the bottom and the top, the first; then, of y = 10 at 5 and
    // x = 10 at 6, y = 10.
    assert_eq!(of(1).unwrap().0, 5);
    assert_near(of(1).unwrap().1, 3.0, "the bottom");
    assert_eq!(of(2).unwrap().0, 5);
    assert_eq!(of(3).unwrap().0, 4);
    assert_near(of(3).unwrap().1, 5.0, "y = 10");
}

#[test]
fn a_face_is_passed_over_only_where_it_cannot_be_the_nearest() {
    // Each line's nearest is the nearest of every face measured alone, whose boxes then keep
    // none from being measured.
    let mut body = plate();
    for (x, y, radius) in [(75.0, 20.0, 6.0), (75.0, 60.0, 3.5), (15.0, 65.0, 4.25)] {
        body = body.bored([x, y], radius, -1.0, 11.0);
    }
    let post = Part::block([60.0, 30.0, 10.0], [8.0, 20.0, 25.0]);
    let ball = make(&Primitive::Sphere { radius: 6.0 }).unwrap();
    let ball = translate(&ball, [90.0, 40.0, 10.0]).unwrap().shape;
    let body = body.and(&post.shape).less(&ball);
    let count = u32::try_from(body.description.faces.len()).unwrap();
    assert!(count > 15, "{count}");
    let ends = [
        ([30.0, 40.0, 0.0], [30.0, 40.0, 10.0]),
        ([75.0, 20.0, 0.0], [75.0, 20.0, 10.0]),
        ([75.0, 60.0, 3.0], [71.0, 57.0, 30.0]),
        ([-20.0, -10.0, 40.0], [120.0, 95.0, 45.0]),
        ([88.0, 41.0, 4.5], [88.5, 39.0, 4.75]),
        ([64.0, 40.0, 60.0], [64.0, 40.0, 36.0]),
    ];
    for (from, to) in ends {
        let alone: Vec<(u32, f64)> = (1..=count)
            .map(|face| {
                let others: Vec<u32> = (1..=count).filter(|&other| other != face).collect();
                let near = nearest(&body.shape, line(from, to, &others));
                assert_eq!(near.face, face);
                (face, near.distance)
            })
            .collect();
        let near = nearest(&body.shape, line(from, to, &[]));
        let least = silico_protocol::nearest_of(alone).unwrap();
        assert_eq!((near.face, near.distance), least, "{from:?} to {to:?}");
    }
}

#[test]
fn a_cone_a_hair_nearer_than_a_flat_side_is_not_passed_over() {
    // A hole through a plate 10 thick narrows from 20 across to 12, its wide end 20 from the
    // line, and the plate's side is 20.0000002 from it: a fifth of a nanometre more. As near as
    // the two are, the plate reaches 20 and no farther.
    let plate = Part::block([-45.0, -30.0, 0.0], [65.000_000_2, 60.0, 10.0]);
    let plate = plate.less(&cone([-30.0, 0.0], (0.0, 10.0), (10.0, 6.0)));
    let ends = [plate.flat(2, 0.0), plate.flat(2, 10.0)];
    let found = nearest(&plate.shape, line([0.0; 3], [0.0, 0.0, 10.0], &ends));
    let short = 20.0 - found.distance;
    assert!((-1e-9..=1e-3).contains(&short), "{found:?}");
}

/// A barrel about z, 40 in radius at its middle, z = 0, its side an arc of radius 30 about a
/// point 10 off its axis: that circle reaches the axis, so OCCT keeps the side as a surface of
/// revolution. It's drawn turned by `start` about z, and goes all the way round from there.
fn barrel(start: f64) -> Shape {
    let end = 30.0 * libm::cos(FRAC_PI_4);
    let (low, high) = ([10.0 + end, -end], [10.0 + end, end]);
    let straight = |start, end| Curve::Line { start, end };
    let regions = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer: vec![
                straight([1.0, -end], low),
                Curve::Arc {
                    center: [10.0, 0.0],
                    start: low,
                    end: high,
                    radius: 30.0,
                    start_angle: -FRAC_PI_4,
                    end_angle: FRAC_PI_4,
                },
                straight(high, [1.0, end]),
                straight([1.0, end], [1.0, -end]),
            ],
            holes: vec![],
        }],
    };
    let axis = Axis {
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
    };
    let faces = make_faces(&regions).unwrap().shape;
    revolution(&faces, &axis, start, TAU).unwrap().shape
}

#[test]
fn a_surface_occt_boxes_by_samples_is_measured_whatever_its_box_says() {
    // OCCT boxes the barrel's side by 33 places round it: turned half a 32nd, the place nearest
    // the line falls midway between two of them, and the box ends at 40 cos(π/32) = 39.807.
    // Hollowed out of a block whose side, 20.1 from the line, comes before 20.193, but not
    // before the barrel's 20.
    let block = Part::block([-50.0; 3], [131.1, 100.0, 100.0]).less(&barrel(PI / 32.0));
    let side = block.face(|face| matches!(face.surface, Surface::Revolution));
    let line = line([60.0, 0.0, 0.0], [61.0, 0.0, 0.0], &[]);
    let found = nearest(&block.shape, line);
    assert_eq!(found.face, side);
    assert!((found.distance - 20.0).abs() < 1e-7, "{found:?}");
    assert_at(found.at, [40.0, 0.0, 0.0]);
}

/// A barrel's side, by its number.
fn side_of(barrel: &Shape) -> u32 {
    let about = describe_whole(barrel).unwrap();
    let is_side = |(_, face): &(u32, &FaceDescription)| matches!(face.surface, Surface::Revolution);
    (1u32..).zip(&about.faces).find(is_side).unwrap().0
}

#[test]
fn a_barrels_side_is_never_said_to_be_farther_than_it_is_from_a_line_along_it() {
    // Lines along the barrel's axis, 60 off it, each past the barrel's middle: 20 off its side
    // there, wherever round it.
    let barrel = barrel(PI / 32.0);
    let side = side_of(&barrel);
    let count = u32::try_from(describe_whole(&barrel).unwrap().faces.len()).unwrap();
    let others: Vec<u32> = (1..=count).filter(|&face| face != side).collect();
    for (half, up) in [(5.0, 1.5), (0.5, 0.45), (20.0, 0.0)] {
        let turns = || (0..63).map(|n| 0.1 * f64::from(n));
        let lines = turns().map(|turn| {
            let (x, y) = (60.0 * libm::cos(turn), 60.0 * libm::sin(turn));
            line([x, y, up - half], [x, y, up + half], &others)
        });
        let lines: Vec<AxisLine> = lines.collect();
        let found = nearest_faces(&barrel, &lines).unwrap();
        for (turn, near) in turns().zip(found) {
            let near = near.unwrap();
            // No more than a rounding farther, and a thousandth nearer at most.
            let short = 20.0 - near.distance;
            assert!((-1e-9..=1e-3).contains(&short), "{half} {turn}: {near:?}");
            // Where it's met is a thousandth farther at most: 0.316 along the line, and so 0.6
            // of that along the arc.
            let middle = [40.0 * libm::cos(turn), 40.0 * libm::sin(turn), 0.0];
            assert!(norm(sub(near.at, middle)) < 0.2, "{half} {turn}: {near:?}");
        }
    }
}

#[test]
fn a_drills_point_is_never_said_to_be_farther_than_it_is_from_a_screw_beside_it() {
    // A block 40 thick, a hole 20 across drilled into its side at x = 100, 40 deep to its point
    // of 118°, and a screw down through the block 10 beside its axis and 4 short of its tip.
    // The screw's axis is √(10² + 3.9914²) = 10.7671 from the point's tip, 111.76° round from
    // the way the point opens: 10.7671 sin(111.76° − 59°) = 8.571673 from its side, where the
    // drilled hole itself is 10 off. However the point is turned about its own axis.
    let tip = 60.0 - 10.0 / libm::tan(59f64.to_radians());
    let corners = [[tip, 0.0], [101.0, 0.0], [101.0, 10.0], [60.0, 10.0]];
    let sides = (0..4).map(|n| Curve::Line {
        start: corners[n],
        end: corners[(n + 1) % 4],
    });
    let region = Region {
        outer: sides.collect(),
        holes: vec![],
    };
    let regions = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![region],
    };
    let faces = make_faces(&regions).unwrap().shape;
    let axis = Axis {
        origin: [0.0; 3],
        direction: [1.0, 0.0, 0.0],
    };
    for turn in (0..12).map(|n| f64::from(n) * PI / 6.0) {
        let drill = revolution(&faces, &axis, turn, TAU).unwrap().shape;
        let drill = translate(&drill, [0.0, 30.0, 20.0]).unwrap().shape;
        let block = Part::block([0.0; 3], [100.0, 60.0, 40.0]).less(&drill);
        let ends = [block.flat(2, 0.0), block.flat(2, 40.0)];
        let found = nearest(
            &block.shape,
            line([50.0, 20.0, 0.0], [50.0, 20.0, 40.0], &ends),
        );
        let short = 8.571_673 - found.distance;
        assert!((-1e-6..=1e-3).contains(&short), "{turn}: {found:?}");
        let is_point = |face: &FaceDescription| matches!(face.surface, Surface::Cone { .. });
        assert_eq!(found.face, block.face(is_point), "{turn}");
    }
}

#[test]
fn a_ring_is_never_said_to_be_farther_than_it_is_from_a_line_in_it() {
    // Beside each of these lines, all of it in the ring, OCCT asked of the whole line says the
    // ring's own face is farther than it is, by 1.35, 0.56, and 0.42. A point's distance from it
    // is |√((√(x² + y²) − R)² + z²) − r|, least where a line is each part of the way along here.
    for (major_radius, minor_radius, from, to, part, far) in [
        (
            10.0,
            6.0,
            [-10.0, 1.2, 4.0],
            [2.8, -8.0, 0.2],
            0.530_609,
            0.512_244,
        ),
        (
            13.0,
            7.0,
            [-7.7, -4.7, 1.4],
            [0.4, -12.1, 4.2],
            0.342_218,
            2.141_123,
        ),
        (
            16.0,
            5.0,
            [5.5, 11.0, 1.5],
            [14.2, 4.2, 3.3],
            0.315_730,
            0.584_640,
        ),
    ] {
        let off = |part: f64| {
            let [x, y, z] = [0, 1, 2].map(|i| from[i] + part * (to[i] - from[i]));
            let round = libm::hypot(x, y) - major_radius;
            (libm::hypot(round, z) - minor_radius).abs()
        };
        assert!((off(part) - far).abs() < 1e-6, "{}", off(part));
        assert!((0..=1000).all(|n| off(f64::from(n) / 1000.0) > far - 1e-6));
        let ring = Primitive::Torus {
            major_radius,
            minor_radius,
        };
        let found = nearest(&make(&ring).unwrap(), line(from, to, &[]));
        let short = far - found.distance;
        assert!((-1e-6..=1e-3).contains(&short), "{found:?} against {far}");
    }
}

#[test]
fn a_request_that_takes_too_many_points_is_refused_and_names_the_face() {
    // Close beside the barrel's side, where its middle is 0.01 off: some two hundred points a
    // line, so a hundred lines are answered, and four hundred are past the 50,000 of a request.
    let barrel = barrel(PI / 32.0);
    let side = side_of(&barrel);
    let count = u32::try_from(describe_whole(&barrel).unwrap().faces.len()).unwrap();
    let others: Vec<u32> = (1..=count).filter(|&face| face != side).collect();
    let close = line([40.01, 0.0, -5.0], [40.01, 0.0, 5.0], &others);
    let found = nearest_faces(&barrel, &vec![close.clone(); 100]).unwrap();
    for near in found {
        let short = 0.01 - near.unwrap().distance;
        assert!((-1e-9..=1e-3).contains(&short), "{near:?}");
    }
    let error = nearest_faces(&barrel, &vec![close; 400]).unwrap_err();
    let refused = Refusal::NearestNotSettled {
        face: side,
        points: 50_000,
    };
    assert_eq!(error.refusal(), &refused);
    assert!(error.cause().unwrap().starts_with("lines."), "{error:?}");
}

#[test]
fn occt_asked_of_the_whole_line_says_the_barrel_is_farther_than_it_is() {
    // Why the side isn't measured from the line itself. This line, from 3.5 below the barrel's
    // middle to 6.5 above, is 20 off it, and OCCT gives the way from its foot instead: √(50² +
    // 3.5²) − 30. Should OCCT come to find it, this fails, and the faces measured from points
    // of the line can be measured from the line again.
    let barrel = barrel(PI / 32.0);
    let side = side_of(&barrel);
    let (x, y) = (60.0 * libm::cos(3.1), 60.0 * libm::sin(3.1));
    let (from, to) = ([x, y, -3.5], [x, y, 6.5]);
    let post = Primitive::Box {
        dx: 1.0,
        dy: 1.0,
        dz: 10.0,
    };
    let post = translate(&make(&post).unwrap(), from).unwrap().shape;
    let about = describe_whole(&post).unwrap();
    let same = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 1e-9;
    let mut edges = (1u32..).zip(&about.edges);
    let edge = edges.find(|(_, edge)| {
        let ends = [edge.start, edge.end];
        ends.iter().any(|&end| same(end, from)) && ends.iter().any(|&end| same(end, to))
    });
    let (edge, side) = (ElementRef::edge(edge.unwrap().0), ElementRef::face(side));
    let found = distance(&post, edge, Some(&barrel), side).unwrap();
    assert_near(found.distance, 2512.25f64.sqrt() - 30.0, "from its foot");
}

#[test]
fn a_groove_round_a_plate_is_nearest_at_its_floor_whichever_way_it_is() {
    // A disc ⌀160, 20 thick, with a groove half round in its side, 5 deep: from r off its
    // middle the groove's floor is 75 − r off, midway along the line, and its rims 80 − r.
    let groove = make(&Primitive::Torus {
        major_radius: 80.0,
        minor_radius: 5.0,
    });
    let disc = Part::rod([0.0, 0.0, -10.0], [0.0, 0.0, 10.0], 80.0).less(&groove.unwrap());
    let own = [disc.flat(2, -10.0), disc.flat(2, 10.0)];
    let places = (0..63).flat_map(|n| [1.0, 20.0, 55.0].map(|r| (f64::from(n) * 0.1, r)));
    let lines: Vec<AxisLine> = places
        .clone()
        .map(|(turn, r)| {
            let (x, y) = (r * libm::cos(turn), r * libm::sin(turn));
            line([x, y, -10.0], [x, y, 10.0], &own)
        })
        .collect();
    for ((turn, r), found) in places.zip(nearest_faces(&disc.shape, &lines).unwrap()) {
        let found = found.unwrap();
        let short = (75.0 - r) - found.distance;
        assert!((-1e-7..=1e-3).contains(&short), "{turn} {r}: {found:?}");
        // Met from a place of the line that's a thousandth farther at most: 0.4 up it, and so
        // 0.03 up the groove.
        assert!(found.at[2].abs() < 0.1, "{turn} {r}: {found:?}");
    }

    // The groove round a face instead, half round and 5 deep, a ring 80 across, and a post 8
    // across standing in it: from the post's axis the groove starts 4 off, whichever way.
    let ring = make(&Primitive::Torus {
        major_radius: 40.0,
        minor_radius: 5.0,
    });
    let ring = ring.unwrap();
    for turn in (0..12).map(|n| 0.55 * f64::from(n)) {
        let at = [40.0 * libm::cos(turn), 40.0 * libm::sin(turn)];
        let [x, y] = at;
        let post = Part::rod([x, y, -8.0], [x, y, 0.0], 4.0);
        let plate = Part::block([-60.0, -60.0, -12.0], [120.0, 120.0, 12.0]);
        let plate = plate.less(&ring).and(&post.shape);
        let is_ring = |face: &FaceDescription| matches!(face.surface, Surface::Torus { .. });
        let faces = (1u32..).zip(&plate.description.faces);
        let others = faces.filter(|(_, face)| !is_ring(face));
        let others: Vec<u32> = others.map(|(number, _)| number).collect();
        let found = nearest(&plate.shape, line([x, y, -12.0], [x, y, 0.0], &others));
        let short = 4.0 - found.distance;
        assert!((-1e-5..=1e-3).contains(&short), "{turn}: {found:?}");
    }
}

#[test]
fn a_line_that_cannot_be_asked_is_refused_by_its_number() {
    let cube = cube(10.0);
    let good = line([5.0; 3], [5.0, 5.0, 6.0], &[]);
    let refused = |bad: AxisLine| {
        let error = nearest_faces(&cube, &[good.clone(), bad]).unwrap_err();
        error.refusal().clone()
    };
    let missing = refused(line([5.0; 3], [6.0; 3], &[2, 7]));
    let expected = Refusal::ElementMissing {
        parameter: "lines.1.except".to_owned(),
        element: silico_protocol::ElementRef::face(7),
        count: 6,
    };
    assert_eq!(missing, expected);
    let at = |refusal: Refusal| refusal.parameter().unwrap().to_owned();
    assert_eq!(at(refused(line([5.0; 3], [5.0; 3], &[]))), "lines.1.to");
    let nan = [0.0, f64::NAN, 0.0];
    assert_eq!(at(refused(line(nan, [5.0; 3], &[]))), "lines.1.from");
    assert_eq!(
        nearest_faces(&cube, &[]).unwrap_err().refusal().parameter(),
        Some("lines")
    );
}

/// What `kernel`'s worker, the fake, says to `request`.
fn on_fake<T: Send + 'static>(
    fake: &FakeKernel,
    request: KernelRequest<T>,
) -> Result<T, silico_core::Error> {
    match fake.submit(fake.generation(), request).wait_timeout(WAIT) {
        Ok(Outcome::Done(result)) => result,
        Ok(_) => panic!("no result from the fake"),
        Err(_) => panic!("no outcome within {WAIT:?}"),
    }
}

#[test]
fn through_a_worker_the_answers_are_the_bridges_and_a_refusal_is_the_fakes() {
    let worker_path = Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker"));
    let mut worker = KernelWorker::start_worker(worker_path).unwrap();
    let shape = cube(10.0);
    let data = ShapeData::checked(Blob::inline(to_brep(&shape).unwrap()), true);
    let lines = vec![
        line([4.0, 5.0, 4.5], [4.0, 5.0, 5.5], &[]),
        line([4.0, 5.0, 4.5], [4.0, 5.0, 5.5], &[1, 2, 3, 4, 5, 6]),
    ];
    let here = nearest_faces(&shape, &lines).unwrap();
    let request = KernelRequest::nearest_faces(&data, lines).unwrap();
    assert_eq!(worker.run(request).unwrap(), here);
    assert_eq!(here[0].unwrap().face, 1);
    assert_near(here[0].unwrap().distance, 4.0, "x = 0");
    assert_eq!(here[1], None);

    // The core can't know how many faces a shape has, so the worker says, as the fake does.
    let fake = FakeKernel::new(1).unwrap();
    let cube = Primitive::Box {
        dx: 10.0,
        dy: 10.0,
        dz: 10.0,
    };
    let faked = on_fake(&fake, KernelRequest::make(cube).unwrap()).unwrap();
    let past = || {
        vec![
            line([0.0; 3], [1.0; 3], &[6]),
            line([0.0; 3], [1.0; 3], &[8]),
        ]
    };
    let said = worker.run(KernelRequest::nearest_faces(&data, past()).unwrap());
    let said = said.unwrap_err();
    assert_eq!(said.code(), ErrorCode::InvalidInput);
    assert_eq!(said.parameter(), Some("lines.1.except"));
    let words = "lines.1.except, face 8, doesn't exist: its shape has faces 1 to 6";
    assert_eq!(said.message(), words);
    let fake_said = on_fake(&fake, KernelRequest::nearest_faces(&faked, past()).unwrap());
    let fake_said = fake_said.unwrap_err();
    assert_eq!(fake_said.message(), words);
    assert_eq!(fake_said.parameter(), said.parameter());
    assert_eq!(fake_said.code(), said.code());
}

#[test]
fn the_worker_refuses_lines_the_core_would_never_send() {
    let mut w = Worker::spawn(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker"))).unwrap();
    let shape = ShapeData::checked(Blob::inline(to_brep(&cube(10.0)).unwrap()), true);
    let good = line([5.0, 5.0, 2.0], [5.0, 5.0, 3.0], &[]);
    let mut ask = |lines: Vec<AxisLine>| {
        let shape = shape.clone();
        w.call(Generation(1), Op::NearestFaces { shape, lines }, WAIT)
    };
    let infinite = line([0.0; 3], [0.0, 0.0, f64::INFINITY], &[]);
    for (lines, parameter) in [
        (vec![], "lines"),
        (vec![good.clone(); 1001], "lines"),
        (vec![good.clone(), infinite], "lines.1.to"),
        (vec![line([0.0; 3], [1.0; 3], &[0])], "lines.0.except"),
    ] {
        let error = ask(lines).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error}");
        assert_eq!(error.parameter(), Some(parameter), "{error}");
    }
    // And it goes on: 2 above the bottom.
    match ask(vec![good]).unwrap() {
        Reply::NearestFaces(found) => {
            assert_eq!(found[0].unwrap().face, 5);
            assert_near(found[0].unwrap().distance, 2.0, "the bottom");
        }
        other => panic!("NearestFaces replied {other:?}"),
    }
}
