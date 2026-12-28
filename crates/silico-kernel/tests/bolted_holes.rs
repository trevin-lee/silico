//! A hole of a finished body read from its wall alone (`silico_core::bolted::hole`;
//! docs/design/bolted-joints.md, sections 2.3 and 4.3), each body cut by the real kernel:
//! faces in pieces read as one, a hole that ends unevenly, narrows, or has a rounded mouth,
//! which of the faces it opens in are its plate's edges, a thread that something cuts and a
//! tapped hole that something parts, the parts a hole goes out through, and the holes that are
//! a screw's neighbours whether or not their own joints fit. Every expected value is by hand,
//! from the bodies' own sizes.

use std::f64::consts::{PI, TAU};
use std::slice;

use super::bolted_parts::{
    AT, Part, assert_at, bar, bar_of, cone, end_of, engaged, halved, hole, hole_part, ledge, mm,
    one, reaches, read, read_across, read_listed, rod, tapped, tapped_reach, thicknesses, turned,
    wall, whole_to,
};
use silico_core::bolted::hole::{Hole, HolePart, Wall};
use silico_core::bolted::reach::{Bound, Reach, neighbours};
use silico_core::bolted::stack::{Entry, Fault, Foot, HoleEnd, Over, Side, Stack};
use silico_core::document::Length;
use silico_kernel::{
    Primitive, Shape, fillet, make, make_faces, nearest_faces, prism, revolution, revolve,
    translate,
};
use silico_protocol::{
    Axis, AxisLine, Curve, EdgeCurve, FaceDescription, FaceRegions, Profile, Region, SketchPlane,
    Surface,
};

/// What a plate's reach says of its width.
fn width(reach: &Reach) -> (Length, Length) {
    (reach.edge, reach.width)
}

/// How far the first plate reaches, no screw near it but its own.
fn first_reach(parts: &[&Part], stack: &Stack) -> Reach {
    let holes: Vec<&Hole> = stack.holes().collect();
    reaches(parts, stack, &holes)[0]
}

/// Whether `got` is `want` to where OCCT has a curve it fits, where two round faces cross.
fn near(got: Length, want: f64) -> bool {
    (got.mm() - want).abs() < 1e-5
}

/// `part` with its round edges of `radius` at `z`, about a line along z, rounded by `by`.
fn eased(part: &Part, radius: f64, z: f64, by: f64) -> Part {
    let edges: Vec<u32> = (1u32..)
        .zip(&part.description.edges)
        .filter(|(_, edge)| {
            matches!(&edge.curve, EdgeCurve::Circle { axis, radius: its }
                if (its - radius).abs() < 1e-9 && (axis.origin[2] - z).abs() < 1e-9)
        })
        .map(|(n, _)| n)
        .collect();
    assert_eq!(edges.len(), 1);
    Part::of(fillet(&part.shape, &edges, by).unwrap())
}

/// A ball of `radius` about `at`.
fn ball(at: [f64; 3], radius: f64) -> Shape {
    let ball = make(&Primitive::Sphere { radius }).unwrap();
    translate(&ball, at).unwrap().shape
}

/// A plate 60 × 40 whose underside is z = 0 and whose top rises along x from 20 to 26.
fn sloped() -> Part {
    across(&[[0.0, 0.0], [60.0, 0.0], [60.0, 26.0], [0.0, 20.0]])
}

/// What's drawn through `corners`, each an x and a z, from y = 0 to 40.
fn across(corners: &[[f64; 2]]) -> Part {
    let count = corners.len();
    let sides = (0..count).map(|n| Curve::Line {
        start: corners[n],
        end: corners[(n + 1) % count],
    });
    let regions = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer: sides.collect(),
            holes: vec![],
        }],
    };
    let side = make_faces(&regions).unwrap().shape;
    Part::of(prism(&side, [0.0; 3], [0.0, 40.0, 0.0]).unwrap())
}

/// The number of `part`'s one flat face that's square to no axis.
fn slope(part: &Part) -> u32 {
    part.face(|face| {
        matches!(&face.surface, Surface::Plane { normal, .. }
            if normal.iter().all(|c| c.abs() < 0.999))
    })
}

#[test]
fn a_seam_between_two_pads_is_no_edge_of_a_plate_a_seat_or_a_tapped_face() {
    // 130 × 40 × 10, drawn as two pads that meet at x = 30, 10 from the hole's axis, whose
    // nearest side is 20 off.
    let pads = |low: f64, thick: f64| {
        Part::block([-40.0, 0.0, low], [70.0, 40.0, thick])
            .and(&Part::block([30.0, 0.0, low], [60.0, 40.0, thick]).shape)
    };
    let cover = pads(0.0, 10.0);
    // Its top is in two faces, or this says nothing.
    assert_eq!(cover.flats(2, 10.0).len(), 2);
    let long = || Part::block([-40.0, 0.0, -12.0], [130.0, 40.0, 12.0]);
    // The hole 10 from the seam, and on it.
    for at in [AT, [30.0, 20.0]] {
        let cover = pads(0.0, 10.0).bored(at, 5.5, -1.0, 11.0);
        let base = long().bored(at, 5.5, -13.0, 1.0);
        let parts = [&cover, &base];
        let walls = [
            vec![wall(0, cover.round(at, 5.5))],
            vec![wall(1, base.round(at, 5.5))],
        ];
        let stack = &read(&parts, &walls, 10.0, false).unwrap()[0];
        assert_eq!(thicknesses(stack), [mm(10.0), mm(12.0)]);
        assert_eq!(stack.head.room, Some(mm(40.0)));
        let holes: Vec<&Hole> = stack.holes().collect();
        assert_eq!(
            width(&reaches(&parts, stack, &holes)[0]),
            (mm(20.0), mm(40.0))
        );
        // Its wall is its own, and it opens in both halves of the top and of the underside.
        let hole = &stack.plates[0].hole;
        assert_eq!((hole.own.len(), hole.opens.len()), (1, 4));
    }

    // In the first pad, 20 from its side; and in the second, 10 past where they meet: each
    // names the very piece of the side that's nearest it.
    for x in [20.0, 40.0] {
        let at = [x, 20.0];
        let post = pads(-30.0, 30.0).bored(at, 3.4, -20.0, 1.0);
        let lid = bar(0.0, 10.0, 4.5).bored([40.0, 20.0], 4.5, -1.0, 11.0);
        let parts = [&lid, &post];
        let walls = [
            vec![wall(0, lid.round(at, 4.5))],
            vec![wall(1, post.round(at, 3.4))],
        ];
        let stack = &read(&parts, &walls, 8.0, true).unwrap()[0];
        let holes: Vec<&Hole> = stack.holes().collect();
        let under = tapped_reach(&parts, tapped(stack), &holes);
        assert_eq!(width(&under), (mm(20.0), mm(40.0)));
        let Bound::Face(face) = under.from else {
            panic!("{under:?}")
        };
        let its = &post.description.faces[face as usize - 1];
        assert!((its.centroid[0] < 30.0) == (x < 30.0), "{x}: {its:?}");
        assert_eq!([under.at[0], under.at[2]], [x, 0.0]);
    }
}

#[test]
fn a_wall_in_halves_is_one_wall_and_listing_both_is_said() {
    let cover = halved(&bar(12.0, 20.0, 5.5));
    let base = bar(0.0, 12.0, 5.5);
    let halves = cover.rounds(AT, 5.5);
    let [first, second] = halves[..] else {
        panic!("{halves:?}")
    };
    let under = vec![wall(1, base.round(AT, 5.5))];
    let parts = [&cover, &base];
    let stack = |walls: Vec<Wall>| read(&parts, &[walls, under.clone()], 10.0, false);
    for half in [first, second] {
        let stacks = stack(vec![wall(0, half)]).unwrap();
        assert_eq!(thicknesses(&stacks[0]), [mm(8.0), mm(12.0)]);
        assert_eq!(stacks[0].head.room, Some(mm(40.0)));
    }
    // The two are one hole, by whichever it's called.
    let [one, other] = [first, second].map(|half| hole(&parts, 0, half));
    assert_eq!((&one.own, one.across), (&other.own, mm(11.0)));
    assert_eq!(other.across, mm(11.0));

    let both = [wall(0, first), wall(0, second)];
    let found = stack(both.to_vec()).unwrap_err();
    assert_eq!(found.faults, [Fault::Twice(both)]);
    let there: Vec<bool> = found.stacks.iter().map(Option::is_some).collect();
    assert_eq!(there, [true, false]);
    // A feature's walls are each listed, so its hole is taken once, and nothing's at fault.
    let listed = [Entry::Feature(both.to_vec()), Entry::Walls(under.clone())];
    let stacks = read_listed(&parts, &listed, 10.0, false).unwrap();
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].head.wall, both[0]);
    // By either half it's no neighbour of itself.
    assert_eq!(neighbours(&one, [&one, &other]), []);
}

#[test]
fn a_wall_in_two_lengths_end_to_end_is_one_thread() {
    // A boss 5 high on a base 20 thick, each bored 6.8 across, then joined: 21 of thread, to
    // the bottom at 4, whichever length is listed.
    let boss = Part::block([10.0, 10.0, 20.0], [20.0, 20.0, 5.0]).bored(AT, 3.4, 19.0, 26.0);
    let base = Part::block([0.0; 3], [60.0, 40.0, 20.0]).bored(AT, 3.4, 4.0, 21.0);
    let base = base.and(&boss.shape);
    let lid = bar(25.0, 35.0, 4.5);
    let lengths = base.rounds(AT, 3.4);
    assert_eq!(lengths.len(), 2);
    let parts = [&lid, &base];
    for length in lengths {
        let walls = [vec![wall(0, lid.round(AT, 4.5))], vec![wall(1, length)]];
        let stack = &read(&parts, &walls, 8.0, true).unwrap()[0];
        let foot = tapped(stack);
        assert_eq!((foot.from, foot.to), (mm(0.0), Some(mm(21.0))));
        assert_eq!(foot.end(&[]), Some(HoleEnd::Closed { at: mm(21.0) }));
        // 30 − 1.6 − 10: all past the lid is in.
        assert_eq!(engaged(stack, 30.0, 30.0, 1.6), mm(18.4));
        // The boss is 20 across.
        let holes: Vec<&Hole> = stack.holes().collect();
        assert_eq!(
            width(&tapped_reach(&parts, foot, &holes)),
            (mm(10.0), mm(20.0))
        );
    }
}

#[test]
fn a_hole_reads_the_same_with_every_face_of_it_in_two() {
    // Sunk, its mouth and its foot chamfered; its foot rounded; and tapped to a drill's point,
    // to a ball's end, and past a rounded mouth.
    let sunk = bar(12.0, 32.0, 5.5)
        .bored(AT, 9.0, 21.4, 33.0)
        .less(&cone(AT, (31.0, 9.0), (32.0, 10.0)))
        .less(&cone(AT, (12.0, 6.0), (12.5, 5.5)));
    let rounded = eased(&bar(12.0, 20.0, 5.5), 5.5, 12.0, 1.0);
    let base = bar(0.0, 12.0, 5.5);
    let all = |stack: &Stack, parts: &[&Part]| {
        let holes: Vec<&Hole> = stack.holes().collect();
        let mut reach: Vec<_> = reaches(parts, stack, &holes).iter().map(width).collect();
        if let Foot::Tapped(tapped) = &stack.foot {
            reach.push(width(&tapped_reach(parts, tapped, &holes)));
        }
        let plates = stack.plates.iter();
        let own: Vec<_> = plates.map(|plate| plate.parts.clone()).collect();
        let head = &stack.head;
        (
            thicknesses(stack),
            (head.inner, head.room, head.parts.clone()),
            own,
            reach,
        )
    };
    for cover in [&sunk, &rounded] {
        let half = halved(cover);
        assert!(half.description.faces.len() > cover.description.faces.len() + 4);
        let whole = one(&[(cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
        let walls = [
            vec![wall(0, half.rounds(AT, 5.5)[0])],
            vec![wall(1, base.round(AT, 5.5))],
        ];
        let parts = [&half, &base];
        let read = read(&parts, &walls, 10.0, false).unwrap();
        assert_eq!(all(&read[0], &parts), all(&whole, &[cover, &base]));
    }

    let under = || Part::block([0.0; 3], [60.0, 40.0, 20.0]).bored(AT, 3.4, 6.0, 21.0);
    let pointed = under().less(&cone(AT, (4.0, 0.0), (6.0, 3.4)));
    let round_ended = under().less(&ball([20.0, 20.0, 6.0], 3.4));
    let eased_in = eased(&under(), 3.4, 20.0, 1.0);
    let lid = bar(20.0, 30.0, 4.5);
    for (what, base, from) in [
        ("pointed", &pointed, 0.0),
        ("round-ended", &round_ended, 0.0),
        ("eased in", &eased_in, 1.0),
    ] {
        let half = halved(base);
        let parts = [&lid, &half];
        let walls = [
            vec![wall(0, lid.round(AT, 4.5))],
            vec![wall(1, half.rounds(AT, 3.4)[0])],
        ];
        let read = read(&parts, &walls, 8.0, true).unwrap();
        let whole = one(&[(&lid, 4.5), (base, 3.4)], 8.0, true).unwrap();
        for stack in [&read[0], &whole] {
            let foot = tapped(stack);
            assert_eq!((foot.from, foot.to), (mm(from), Some(mm(14.0))), "{what}");
            let bottom = HoleEnd::Closed { at: mm(14.0) };
            assert_eq!(foot.end(&[]), Some(bottom), "{what}");
        }
        assert_eq!(all(&read[0], &parts), all(&whole, &[&lid, base]), "{what}");
    }
}

#[test]
fn a_cover_whose_arm_is_flush_with_it_sits_on_the_rim_it_reaches() {
    // A block 30 thick with a recess 60 across, 20 deep. A disc 50 across alone would fit in
    // it; its arm, 45 long, doesn't, so the two sit on the rim.
    let block = Part::block([-30.0, -30.0, 0.0], [100.0, 100.0, 30.0])
        .bored(AT, 30.0, 10.0, 31.0)
        .bored(AT, 5.5, -1.0, 11.0);
    let cover = Part::rod([20.0, 20.0, 30.0], [20.0, 20.0, 34.0], 25.0)
        .and(&Part::block([30.0, 15.0, 30.0], [35.0, 10.0, 4.0]).shape)
        .bored(AT, 5.5, 29.0, 35.0);
    let stack = one(&[(&cover, 5.5), (&block, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(30.0)]);
    assert_eq!(stack.head.room, Some(mm(50.0)));
}

#[test]
fn a_spotface_on_a_slope_is_a_seat_and_the_slope_no_edge() {
    // The hole's side is 20 off, and the slope passes the spotface's rim √(10² + 1²) off.
    let base = bar(-12.0, 0.0, 5.5);
    let spot = sloped()
        .bored(AT, 5.5, -1.0, 30.0)
        .bored(AT, 10.0, 20.0, 30.0);
    let stack = one(&[(&spot, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(20.0), mm(12.0)]);
    assert_eq!(stack.head.room, Some(mm(20.0)));
    let holes: Vec<&Hole> = stack.holes().collect();
    let reach = reaches(&[&spot, &base], &stack, &holes)[0];
    assert_eq!(width(&reach), (mm(20.0), mm(40.0)));
    assert!(stack.plates[0].hole.opens.contains(&slope(&spot)));
    // The spotface comes out unevenly, so how deep it is isn't said.
    let spotted = HolePart {
        depth: None,
        ..hole_part(20.0, 20.0, 0.0)
    };
    assert_eq!(stack.head.parts, [spotted]);

    // With another plate on the slope there's no flat face to meet it; and spotfaced, none
    // that a plate which goes √(40² + 20²) from the screw fits on, nor a cap 21 across.
    let lid = bar(26.0, 36.0, 5.5);
    let plain = sloped().bored(AT, 5.5, -1.0, 30.0);
    let found = one(&[(&lid, 5.5), (&plain, 5.5)], 10.0, false).unwrap_err();
    let uneven = Fault::NotFlat {
        wall: wall(1, plain.round(AT, 5.5)),
        side: Side::Head,
        face: slope(&plain),
    };
    assert_eq!(found, [uneven]);
    let cap = |radius: f64| {
        Part::rod([20.0, 20.0, 20.0], [20.0, 20.0, 24.0], radius).bored(AT, 5.5, 19.0, 25.0)
    };
    for (over, reaches) in [(&lid, 44.721_360), (&cap(10.5), 10.5)] {
        let found = one(&[(over, 5.5), (&spot, 5.5)], 10.0, false).unwrap_err();
        let too_wide = Fault::TooWide {
            wall: wall(1, spot.round(AT, 5.5)),
            side: Side::Head,
            face: slope(&spot),
            floor: mm(20.0),
            reaches: Some(mm(reaches)),
        };
        assert_eq!(found, [too_wide]);
    }
    // Nor on the wider of two floors; and one that a groove makes no wider is as it is.
    let narrow = plain.bored(AT, 8.0, 18.0, 30.0);
    for (spot, over, floor) in [
        (narrow.bored(AT, 10.0, 20.5, 30.0), 12.0, 20.0),
        (narrow.bored(AT, 9.0, 19.0, 20.0), 9.0, 16.0),
    ] {
        let found = one(&[(&cap(over), 5.5), (&spot, 5.5)], 10.0, false).unwrap_err();
        let too_wide = Fault::TooWide {
            wall: wall(1, spot.round(AT, 5.5)),
            side: Side::Head,
            face: slope(&spot),
            floor: mm(floor),
            reaches: Some(mm(over)),
        };
        assert_eq!(found, [too_wide]);
    }
    // Nor what's under a head: as wide as the spotface, it's on it; and wider, by any odd
    // number of nanometres, there's nothing flat for it, and it reaches half of that at least.
    let headed = |head: f64| {
        let listed = [(&spot, 0), (&base, 1)]
            .map(|(part, body)| Entry::Walls(vec![wall(body, part.round(AT, 5.5))]));
        read_across(&[&spot, &base], &listed, 10.0, head, Some(15.0))
    };
    assert_eq!(headed(20.0).unwrap()[0].head.face, spot.flat(2, 20.0));
    let too_wide = Fault::TooWide {
        wall: wall(0, spot.round(AT, 5.5)),
        side: Side::Head,
        face: slope(&spot),
        floor: mm(20.0),
        reaches: Some(mm(11.000_001)),
    };
    assert_eq!(headed(22.000_001).unwrap_err().faults, [too_wide]);
    // Two that face each other by slopes, one of them spotfaced: neither has anything flat.
    let under = across(&[[0.0, 24.0], [60.0, 30.0], [60.0, 50.0], [0.0, 50.0]])
        .bored(AT, 5.5, 20.0, 51.0)
        .bored(AT, 10.0, 20.0, 28.0);
    let found = one(&[(&under, 5.5), (&plain, 5.5)], 10.0, false).unwrap_err();
    let uneven = Fault::NotFlat {
        wall: wall(0, under.round(AT, 5.5)),
        side: Side::Nut,
        face: slope(&under),
    };
    assert_eq!(found, [uneven]);
    // One whose edge the kernel has to measure, cut aslant by a round bar, isn't said to fit.
    let aslant = cap(9.0).less(&rod([10.0, 28.0, 18.0], [30.0, 28.0, 26.0], 2.0));
    let found = one(&[(&aslant, 5.5), (&spot, 5.5)], 10.0, false).unwrap_err();
    assert!(
        matches!(found[..], [Fault::TooWide { reaches: None, .. }]),
        "{found:?}"
    );
    // A peg that stands on the slope is no hole of it, though what tells is at its top alone.
    let peg = sloped().and(&rod([20.0, 20.0, 60.0], [20.0, 20.0, 10.0], 5.5));
    let found = one(&[(&lid, 5.5), (&peg, 5.5)], 10.0, false).unwrap_err();
    assert_eq!(found, [Fault::NoHole(wall(1, peg.round(AT, 5.5)))]);
    // A cap that fits on the spotface's floor meets that, standing proud of the slope or not.
    for radius in [9.0, 10.0] {
        let stack = one(&[(&cap(radius), 5.5), (&spot, 5.5)], 10.0, false).unwrap();
        assert_eq!(thicknesses(&stack), [mm(4.0), mm(20.0)]);
    }
}

#[test]
fn a_counterbore_broken_through_a_side_seats_a_head_and_meets_no_plate() {
    // 8 from the side y = 0, counterbored 18 across, so it breaks out there.
    let at = [20.0, 8.0];
    let plate = |low: f64, high: f64| {
        let plate = Part::block([0.0, 0.0, low], [60.0, 40.0, high - low]);
        plate.bored(at, 5.5, low - 1.0, high + 1.0)
    };
    let read = |over: &Part, under: &Part| {
        let walls = [
            vec![wall(0, over.round(at, 5.5))],
            vec![wall(1, under.round(at, 5.5))],
        ];
        read(&[over, under], &walls, 10.0, false)
    };
    let (sunk, base) = (
        plate(0.0, 20.0).bored(at, 9.0, 9.4, 21.0),
        plate(-12.0, 0.0),
    );
    let stack = &read(&sunk, &base).unwrap()[0];
    assert_eq!(thicknesses(stack), [mm(9.4), mm(12.0)]);
    // What's left of its floor is 8 to the side.
    assert_eq!(stack.head.room, Some(mm(16.0)));
    let holes: Vec<&Hole> = stack.holes().collect();
    let reach = reaches(&[&sunk, &base], stack, &holes)[0];
    let side = Bound::Face(sunk.flat(1, 0.0));
    assert_eq!(
        (reach.edge, reach.width, reach.from),
        (mm(8.0), mm(16.0), side)
    );

    // The same 3 deep, where the plates meet: from either side it's that wall that's in the
    // way, and the plates aren't 3 apart.
    let relief = |part: Part, low: f64| part.bored(at, 9.0, low, low + 4.0);
    let (above, below) = (
        relief(plate(0.0, 20.0), -1.0),
        relief(plate(-12.0, 0.0), -3.0),
    );
    // 18 across, where the side it comes out in is 8 off.
    let broken = |part: &Part, body: usize, side: Side| Fault::Broken {
        wall: wall(body, part.round(at, 5.5)),
        side,
        face: part.rounds(at, 9.0)[0],
        across: mm(18.0),
        through: Some((part.flat(1, 0.0), mm(8.0))),
    };
    // A mouth chamfered 0.5 is no way out of that.
    let eased = relief(plate(0.0, 20.0), -1.0).less(&cone(at, (0.0, 9.5), (0.5, 9.0)));
    for above in [&above, &eased] {
        let found = read(above, &base).unwrap_err().faults;
        assert_eq!(found, [broken(above, 0, Side::Nut)]);
    }
    let found = read(&plate(0.0, 20.0), &below).unwrap_err().faults;
    assert_eq!(found, [broken(&below, 1, Side::Head)]);

    // Where it only comes out over a chamfer of the plate's edge, 1 by 45° and 8.5 off where
    // the plates meet, that's what it runs into; and a joint read by its mouth alone, uneven
    // there, says so.
    let at = [9.5, 20.0];
    let bevelled = across(&[
        [0.0, 1.0],
        [1.0, 0.0],
        [60.0, 0.0],
        [60.0, 20.0],
        [0.0, 20.0],
    ]);
    let bevelled = bevelled
        .bored(at, 5.5, -1.0, 21.0)
        .bored(at, 9.0, -1.0, 3.0);
    let base = Part::block([0.0, 0.0, -12.0], [60.0, 40.0, 12.0]).bored(at, 5.5, -13.0, 1.0);
    let broken = |part: &Part, at: [f64; 2], through: Option<(u32, Length)>| Fault::Broken {
        wall: wall(0, part.round(at, 5.5)),
        side: Side::Nut,
        face: part.rounds(at, 9.0)[0],
        across: mm(18.0),
        through,
    };
    let walls = [
        vec![wall(0, bevelled.round(at, 5.5))],
        vec![wall(1, base.round(at, 5.5))],
    ];
    let found = super::bolted_parts::read(&[&bevelled, &base], &walls, 10.0, false);
    let chamfer = (slope(&bevelled), mm(8.5));
    assert_eq!(
        found.unwrap_err().faults,
        [broken(&bevelled, at, Some(chamfer))]
    );
    // Into another as deep beside it, 14 off and as wide, it's no nearer than its own wall.
    let base = bar(-12.0, 0.0, 5.5);
    let twice = bar(0.0, 20.0, 5.5)
        .bored(AT, 9.0, -1.0, 3.0)
        .bored([34.0, 20.0], 9.0, -1.0, 3.0);
    let found = one(&[(&twice, 5.5), (&base, 5.5)], 10.0, false).unwrap_err();
    assert_eq!(found, [broken(&twice, AT, None)]);
    // In a corner with two sides 8 off, it's the one whose edge there has the lower number.
    let corner = Part::block([12.0, 12.0, 0.0], [48.0, 48.0, 20.0])
        .bored(AT, 5.5, -1.0, 21.0)
        .bored(AT, 9.0, -1.0, 3.0);
    let of = |face: u32| &corner.topology.face_edges[face as usize - 1];
    let straight = |edge: &&u32| {
        corner.description.edges[**edge as usize - 1]
            .curve
            .is_straight()
    };
    let first = of(corner.flat(2, 3.0))
        .iter()
        .filter(straight)
        .min()
        .unwrap();
    let sides = [corner.flat(0, 12.0), corner.flat(1, 12.0)];
    let first = sides.into_iter().find(|&side| of(side).contains(first));
    let found = one(&[(&corner, 5.5), (&base, 5.5)], 10.0, false).unwrap_err();
    assert_eq!(
        found,
        [broken(&corner, AT, Some((first.unwrap(), mm(8.0))))]
    );
}

#[test]
fn a_lid_in_a_pocket_with_a_corner_round_about_its_screw_meets_its_floor() {
    // A pocket 10 deep in a block, its corner 9 in radius about the screw, and a lid in it
    // that's 1 smaller: the pocket's corner stands where a broken counterbore's would.
    let within = |radius: f64, low: f64, high: f64| {
        let [x, y] = AT;
        let tall = high - low;
        Part::block([x, y - radius, low], [40.0, 20.0 + radius, tall])
            .and(&Part::block([x - radius, y, low], [40.0 + radius, 20.0, tall]).shape)
            .and(&rod([x, y, low], [x, y, high], radius))
    };
    let base = Part::block([0.0; 3], [70.0, 50.0, 20.0])
        .less(&within(9.0, 10.0, 21.0).shape)
        .bored(AT, 3.4, 2.0, 11.0);
    let lid = within(8.0, 10.0, 20.0).bored(AT, 4.5, 9.0, 21.0);
    let stack = one(&[(&lid, 4.5), (&base, 3.4)], 8.0, true).unwrap();
    assert_eq!(thicknesses(&stack), [mm(10.0)]);
    let foot = tapped(&stack);
    assert_eq!((foot.from, foot.to), (mm(0.0), Some(mm(8.0))));
    // Held 2 up, it's that far off the floor, and not that the corner's in its way.
    let held = within(8.0, 12.0, 22.0).bored(AT, 4.5, 11.0, 23.0);
    let found = one(&[(&held, 4.5), (&base, 3.4)], 8.0, true).unwrap_err();
    let apart = Fault::Apart {
        walls: [wall(0, held.round(AT, 4.5)), wall(1, base.round(AT, 3.4))],
        by: mm(2.0),
    };
    assert_eq!(found, [apart]);
}

#[test]
fn a_thread_counts_as_far_as_its_wall_is_whole() {
    let lid = bar(20.0, 30.0, 4.5);
    let has = |base: &Part| {
        let stack = one(&[(&lid, 4.5), (base, 3.4)], 8.0, true).unwrap();
        let (to, cut) = whole_to(&[&lid, base], tapped(&stack));
        // An M8 × 25 threaded all along, a washer 1.6 thick under it: 13.4 past the lid.
        let engaged = stack.engaged(to, mm(25.0), mm(25.0), mm(1.6)).unwrap();
        (stack, to, cut, engaged)
    };
    let is_round = |part: &Part, face: Option<u32>, radius: f64| {
        let face = &part.description.faces[face.unwrap() as usize - 1];
        matches!(&face.surface, Surface::Cylinder { radius: its, .. } if (its - radius).abs() < 1e-9)
    };

    // Through a block 20 thick into a bore 16 across along its underside: 20 less its 8, where
    // it opens into that.
    let bore = rod([-1.0, 20.0, 0.0], [61.0, 20.0, 0.0], 8.0);
    let into = bar(0.0, 20.0, 3.4).less(&bore);
    let (stack, to, cut, engaged) = has(&into);
    let foot = tapped(&stack);
    assert_eq!(foot.to, None);
    assert!(
        near(to, 12.0) && is_round(&into, cut, 8.0),
        "{to:?} {cut:?}"
    );
    let open = HoleEnd::Open {
        at: to,
        into: cut.unwrap(),
    };
    assert_eq!(end_of(&[&lid, &into], foot), open);
    assert!(near(engaged, 12.0), "{engaged:?}");

    // The design's base, 16 deep, a hole 6 across drilled across it 8 down: 5 whole.
    let deep = || Part::block([0.0; 3], [60.0, 40.0, 20.0]).bored(AT, 3.4, 4.0, 21.0);
    let across = |z: f64, radius: f64| rod([-1.0, 20.0, z], [61.0, 20.0, z], radius);
    let cross = deep().less(&across(12.0, 3.0));
    let (stack, to, cut, engaged) = has(&cross);
    let foot = tapped(&stack);
    assert_eq!((foot.from, foot.to), (mm(0.0), Some(mm(16.0))));
    let closed = HoleEnd::Closed { at: mm(16.0) };
    assert_eq!(end_of(&[&lid, &cross], foot), closed);
    assert!(
        near(to, 5.0) && is_round(&cross, cut, 3.0),
        "{to:?} {cut:?}"
    );
    assert!(near(engaged, 5.0), "{engaged:?}");

    // One 1 across, 15 down, is past the screw's tip; and with both, it's the nearer.
    let (_, to, _, engaged) = has(&deep().less(&across(5.0, 0.5)));
    assert!(near(to, 14.5), "{to:?}");
    assert_eq!(engaged, mm(13.4));
    let both = deep().less(&across(5.0, 0.5)).less(&across(12.0, 3.0));
    assert!(near(has(&both).1, 5.0));

    // One 6 across from one side alone, its wall in two halves about y = 20: from the nearer
    // half's rim it's 5 down, and from the other's it's farther off than that.
    let one_side = deep().less(&rod([20.0, 0.0, 12.0], [20.0, 18.0, 12.0], 3.0));
    let half = halved(&one_side);
    let walls = [
        vec![wall(0, lid.round(AT, 4.5))],
        vec![wall(1, half.rounds(AT, 3.4)[0])],
    ];
    let stack = &read(&[&lid, &half], &walls, 8.0, true).unwrap()[0];
    let foot = tapped(stack);
    assert_eq!(foot.starts.edges.len(), 2);
    assert_eq!(foot.asks().len(), 2 * foot.cuts.len());
    let (to, _) = whole_to(&[&lid, &half], foot);
    assert!(near(to, 5.0), "{to:?}");

    // Past a chamfer 1 deep the way is from the wall's own rim, and what counts, from where
    // the base starts: whole to 5, so 4 of it wall.
    let eased = cross.less(&cone(AT, (19.0, 3.4), (20.0, 4.4)));
    let (stack, to, _, engaged) = has(&eased);
    assert_eq!(tapped(&stack).from, mm(1.0));
    assert!(near(to, 5.0) && near(engaged, 4.0), "{to:?} {engaged:?}");

    // A cut nobody measured isn't one that's nowhere near.
    let foot = tapped(&stack);
    assert!(!foot.cuts.is_empty());
    for measured in [vec![], vec![f64::NAN; foot.asks().len()]] {
        assert_eq!(foot.whole_to(&measured), None);
        assert_eq!(foot.end(&measured), None);
    }
}

#[test]
fn the_parts_of_a_sunk_head_are_a_face_each() {
    // 1.6 left under an M3's head, its counterbore 6.5 across and 3.4 deep; the same with its
    // mouth chamfered 0.6; and a funnel from 6.5 at its floor to 12.
    let base = bar(-5.0, 0.0, 1.7);
    let plate = || bar(0.0, 5.0, 1.7);
    let sunk = || plate().bored(AT, 3.25, 1.6, 6.0);
    let deburred = sunk().less(&cone(AT, (4.4, 3.25), (5.0, 3.85)));
    let funnel = plate().less(&cone(AT, (1.6, 3.25), (5.0, 6.0)));
    for (cover, parts) in [
        (&sunk(), vec![hole_part(6.5, 6.5, 3.4)]),
        (
            &deburred,
            vec![hole_part(6.5, 6.5, 2.8), hole_part(6.5, 7.7, 0.6)],
        ),
        (&funnel, vec![hole_part(6.5, 12.0, 3.4)]),
    ] {
        let stack = one(&[(cover, 1.7), (&base, 1.7)], 3.0, false).unwrap();
        assert_eq!(thicknesses(&stack), [mm(1.6), mm(5.0)]);
        assert_eq!(
            (&stack.head.parts, stack.head.room),
            (&parts, Some(mm(6.5)))
        );
    }
}

#[test]
fn a_hole_that_narrows_past_its_wall_is_closed_and_one_with_a_rounded_mouth_is_not() {
    let cover = bar(30.0, 40.0, 5.5);
    let block = || Part::block([0.0; 3], [60.0, 40.0, 30.0]);
    let blind = || block().bored(AT, 5.5, 10.0, 31.0);
    // OCCT leaves the bead in two halves, one face named by the first.
    let is = |kind: fn(&Surface) -> bool| {
        move |part: &Part| {
            let faces = &part.description.faces;
            let first = faces.iter().position(|face| kind(&face.surface));
            u32::try_from(first.unwrap() + 1).unwrap()
        }
    };
    let conical = is(|surface| matches!(surface, Surface::Cone { .. }));
    let round = is(|surface| matches!(surface, Surface::Torus { .. }));
    let sphere = is(|surface| matches!(surface, Surface::Sphere { .. }));
    // By a cone, to 6 across and on through; by a ball's end; by a bottom rounded where it
    // meets the wall; and by a bead round it, 9 across at its narrowest.
    let coned = blind()
        .less(&cone(AT, (7.5, 3.0), (10.0, 5.5)))
        .bored(AT, 3.0, -1.0, 8.0);
    let ended = blind().less(&ball([20.0, 20.0, 10.0], 5.5));
    let floored = eased(&blind(), 5.5, 10.0, 1.0);
    let bead = make(&Primitive::Torus {
        major_radius: 6.0,
        minor_radius: 1.5,
    });
    let bead = translate(&bead.unwrap(), [20.0, 20.0, 15.0]).unwrap().shape;
    let beaded = bar(0.0, 30.0, 5.5).and(&bead);
    // And by a throat 5.5 off the axis where it starts, 25° above its narrowest, and that goes on
    // to 80° under it: it's 5.6158 off in the middle of that, and 4.9378 at its narrowest.
    let major = 6.0f64.mul_add(libm::cos(25f64.to_radians()), 5.5);
    let ring = make(&Primitive::Torus {
        major_radius: major,
        minor_radius: 6.0,
    });
    let level = 6.0 * libm::sin(80f64.to_radians());
    let ring = translate(&ring.unwrap(), [20.0, 20.0, level])
        .unwrap()
        .shape;
    let foot = level + 6.0 * libm::sin(25f64.to_radians());
    let throat = Part::rod([20.0, 20.0, 0.0], [20.0, 20.0, foot], major).less(&ring);
    let throated = block().bored(AT, 5.5, foot, 31.0).less(&throat.shape);
    for (what, base, face) in [
        ("coned", &coned, conical(&coned)),
        ("ball-ended", &ended, sphere(&ended)),
        ("rounded below", &floored, round(&floored)),
        ("beaded", &beaded, round(&beaded)),
        ("throated", &throated, round(&throated)),
    ] {
        // The highest of its walls, where a bead has parted it.
        let walls = base.rounds(AT, 5.5);
        let high = |face: &u32| base.description.faces[*face as usize - 1].centroid[2];
        let top = walls.into_iter().max_by(|a, b| high(a).total_cmp(&high(b)));
        let walls = [
            vec![wall(0, cover.round(AT, 5.5))],
            vec![wall(1, top.unwrap())],
        ];
        let found = read(&[&cover, base], &walls, 10.0, false).unwrap_err();
        let closed = Fault::Closed {
            wall: walls[1][0],
            side: Side::Nut,
            face,
        };
        assert_eq!(found.faults, [closed], "{what}");
    }

    // A mouth rounded by 1 takes nothing from the plate's thickness, and the head bears past
    // it; the plate has 1 less round the hole there.
    let base = bar(0.0, 12.0, 5.5);
    let mouth = eased(&bar(12.0, 20.0, 5.5), 5.5, 20.0, 1.0);
    let stack = one(&[(&mouth, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(12.0)]);
    assert_eq!((stack.head.inner, stack.head.parts), (mm(13.0), vec![]));
    assert_eq!(
        stack.plates[0].parts,
        [vec![hole_part(11.0, 13.0, 1.0)], vec![]]
    );

    // A countersink straight into a round bar opens in the bar's side.
    let bar_across = Part::rod([20.0, 0.0, 50.0], [20.0, 40.0, 50.0], 20.0)
        .bored(AT, 5.5, 20.0, 80.0)
        .less(&cone(AT, (66.0, 5.5), (72.0, 11.5)));
    let side = bar_across.face(|face| {
        matches!(&face.surface, Surface::Cylinder { axis, .. } if axis.direction[1].abs() > 0.999)
    });
    let under = bar(18.0, 30.0, 5.5);
    let found = one(&[(&bar_across, 5.5), (&under, 5.5)], 10.0, false).unwrap_err();
    let uneven = Fault::NotFlat {
        wall: wall(0, bar_across.round(AT, 5.5)),
        side: Side::Head,
        face: side,
    };
    assert_eq!(found, [uneven]);
}

#[test]
fn screws_from_either_side_of_a_plate_are_neighbours() {
    // 25 apart in a plate 30 thick, 40 from its sides, each counterbored 18 across to leave 8
    // under its head: one clamps the bottom 8, the other the top 8.
    let (a, b) = ([40.0, 40.0], [65.0, 40.0]);
    let plate = Part::block([0.0; 3], [105.0, 80.0, 30.0])
        .bored(a, 5.5, -1.0, 9.0)
        .bored(a, 9.0, 8.0, 31.0)
        .bored(b, 5.5, 21.0, 31.0)
        .bored(b, 9.0, -1.0, 22.0);
    let below = Part::block([30.0, 30.0, -10.0], [20.0, 20.0, 10.0]).bored(a, 5.5, -11.0, 1.0);
    let above = Part::block([55.0, 30.0, 30.0], [20.0, 20.0, 10.0]).bored(b, 5.5, 29.0, 41.0);
    let parts = [&plate, &below, &above];
    let walls = |body: usize, at| vec![wall(body, parts[body].round(at, 5.5))];
    let down = read(&parts, &[walls(0, a), walls(1, a)], 10.0, false).unwrap();
    let up = read(&parts, &[walls(0, b), walls(2, b)], 10.0, false).unwrap();
    let holes: Vec<&Hole> = down[0].holes().chain(up[0].holes()).collect();
    for (stack, other) in [(&down[0], b), (&up[0], a)] {
        assert_eq!(stack.plates[0].thickness, mm(8.0));
        let reach = reaches(&parts, stack, &holes)[0];
        let screw = Bound::Screw(wall(0, plate.round(other, 5.5)));
        assert_eq!(
            (reach.edge, reach.width, reach.from),
            (mm(40.0), mm(25.0), screw)
        );
    }
}

#[test]
fn a_joint_that_stops_fitting_moves_no_others_width() {
    // Two holes 20 apart in a plate 60 × 40, the second under a cover of its own.
    let other = [40.0, 20.0];
    let plate = bar(0.0, 10.0, 5.5).bored(other, 5.5, -1.0, 11.0);
    let base = bar(-12.0, 0.0, 5.5);
    let reach = |gap: f64| {
        let small = Part::block([32.0, 10.0, 10.0 + gap], [16.0, 20.0, 8.0]);
        let small = small.bored(other, 5.5, 9.0, 20.0);
        let parts = [&plate, &base, &small];
        let walls = |body: usize, at| vec![wall(body, parts[body].round(at, 5.5))];
        let first = read(&parts, &[walls(0, AT), walls(1, AT)], 10.0, false).unwrap();
        let second = [walls(2, other), walls(0, other)];
        let fits = read(&parts, &second, 10.0, false);
        // Every wall either joint lists, whether or not it fits.
        let listed = [walls(0, AT), walls(1, AT), second.concat()].concat();
        let holes: Vec<Hole> = listed
            .iter()
            .map(|wall| hole(&parts, wall.body, wall.face))
            .collect();
        let holes: Vec<&Hole> = holes.iter().collect();
        (fits, width(&reaches(&parts, &first[0], &holes)[0]))
    };
    let (fits, its) = reach(0.0);
    assert!(fits.is_ok());
    assert_eq!(its, (mm(20.0), mm(20.0)));
    let (fits, its) = reach(0.2);
    let faults = fits.unwrap_err().faults;
    assert!(
        matches!(faults[..], [Fault::Apart { by, .. }] if by == mm(0.2)),
        "{faults:?}"
    );
    assert_eq!(its, (mm(20.0), mm(20.0)));
}

#[test]
fn what_ends_a_neighbours_tapped_hole_is_no_edge() {
    // 15 along from a plate's own hole, another joint's, tapped 6.8 across: 12 deep to a
    // drill's point, 12 deep and flat, and through, its foot chamfered.
    let beside = [35.0, 20.0];
    let blind = || bar(0.0, 20.0, 5.5).bored(beside, 3.4, 8.0, 21.0);
    let pointed = blind().less(&cone(beside, (6.0, 0.0), (8.0, 3.4)));
    let through = bar(0.0, 20.0, 5.5)
        .bored(beside, 3.4, -1.0, 21.0)
        .less(&cone(beside, (0.0, 4.4), (1.0, 3.4)));
    let base = bar(-12.0, 0.0, 5.5);
    let lid = Part::block([0.0, 0.0, 20.0], [60.0, 40.0, 8.0]).bored(beside, 4.5, 19.0, 29.0);
    for (mid, long) in [(&pointed, 14.0), (&blind(), 12.0), (&through, 20.0)] {
        let parts = [mid, &base, &lid];
        let walls = |n: usize, at, radius| vec![wall(n, parts[n].round(at, radius))];
        let ours = [walls(0, AT, 5.5), walls(1, AT, 5.5)];
        let theirs = [walls(2, beside, 4.5), walls(0, beside, 3.4)];
        let ours = read(&parts, &ours, 10.0, false).unwrap();
        let theirs = read(&parts, &theirs, 8.0, true).unwrap();
        let holes: Vec<&Hole> = ours[0].holes().chain(theirs[0].holes()).collect();
        assert_eq!(
            width(&reaches(&parts, &ours[0], &holes)[0]),
            (mm(20.0), mm(15.0))
        );
        // It's as long as it goes, its point's tip the end of it.
        let [from, to] = tapped(&theirs[0]).hole.ends;
        assert!(
            ((to[2] - from[2]).abs() - long).abs() < 1e-9,
            "{from:?} {to:?}"
        );
    }
}

#[test]
fn a_neighbour_is_one_in_the_same_plate_and_a_side_as_near_is_the_side() {
    // Two holes 40 apart, 20 from their plate's sides: the way to the other is no less than
    // the way to a side, twice.
    let two = [AT, [60.0, 20.0]];
    let plate = |low: f64| {
        let block = Part::block([0.0, 0.0, low], [80.0, 40.0, 10.0]);
        let bored = |part: Part, at| part.bored(at, 5.5, low - 1.0, low + 11.0);
        two.into_iter().fold(block, bored)
    };
    let (cover, base) = (plate(10.0), plate(0.0));
    let parts = [&cover, &base];
    let walls = |n: usize| two.map(|at| wall(n, parts[n].round(at, 5.5))).to_vec();
    let stacks = read(&parts, &[walls(0), walls(1)], 10.0, false).unwrap();
    let holes: Vec<&Hole> = stacks.iter().flat_map(Stack::holes).collect();
    for stack in &stacks {
        for reach in reaches(&parts, stack, &holes) {
            assert_eq!(width(&reach), (mm(20.0), mm(40.0)));
            assert!(matches!(reach.from, Bound::Face(_)), "{reach:?}");
        }
    }

    // Two covers side by side on one base, their holes 30 apart, the second's 10 from where
    // they meet: a screw in the one is nothing to the other.
    let next = [50.0, 20.0];
    let first = Part::block([0.0, 0.0, 10.0], [40.0, 40.0, 10.0]).bored(AT, 5.5, 9.0, 21.0);
    let second = Part::block([40.0, 0.0, 10.0], [40.0, 40.0, 10.0]).bored(next, 5.5, 9.0, 21.0);
    let base = Part::block([0.0; 3], [80.0, 40.0, 10.0])
        .bored(AT, 5.5, -1.0, 11.0)
        .bored(next, 5.5, -1.0, 11.0);
    let parts = [&first, &second, &base];
    let joint = |body: usize, at| {
        let walls = [body, 2].map(|n| vec![wall(n, parts[n].round(at, 5.5))]);
        read(&parts, &walls, 10.0, false).unwrap().remove(0)
    };
    let stacks = [joint(0, AT), joint(1, next)];
    let holes: Vec<&Hole> = stacks.iter().flat_map(Stack::holes).collect();
    let widths = stacks.each_ref().map(|stack| {
        let reach = reaches(&parts, stack, &holes);
        [width(&reach[0]), width(&reach[1])]
    });
    let alike = (mm(20.0), mm(30.0));
    assert_eq!(widths[0], [(mm(20.0), mm(40.0)), alike]);
    assert_eq!(widths[1], [(mm(10.0), mm(20.0)), alike]);
}

#[test]
fn a_round_face_a_hole_opens_in_is_still_its_plates_edge() {
    // A round bar 30 across, a flat milled 10 under its axis, bolted down 50 from its end: 21
    // thick at the screw, spotfaced 18 across or milled flat. Its side is nearest at the
    // spotface's cut in it, 9 off and 12 up where the seat is 11, or at the milled flat's edge.
    let at = [20.0, 50.0];
    let bar_across = Part::rod([20.0, 0.0, 0.0], [20.0, 200.0, 0.0], 15.0)
        .less(&Part::block([0.0, -1.0, -16.0], [40.0, 202.0, 6.0]).shape)
        .bored(at, 5.5, -11.0, 16.0);
    // Every piece of the bar's side, by its number: the side is in two along its seam, level
    // with its axis, and a second flat parts the upper one.
    let sides = |part: &Part| -> Vec<u32> {
        let is = |face: &FaceDescription| matches!(&face.surface, Surface::Cylinder { axis, .. } if axis.direction[1].abs() > 0.999);
        let faces = (1u32..).zip(&part.description.faces);
        let found = faces.filter(|(_, face)| is(face));
        found.map(|(number, _)| number).collect()
    };
    // Those of them `far` from the screw between the bar's two flats.
    let so_far = |part: &Part, far: f64| -> Vec<u32> {
        let all = 1..=part.description.faces.len() as u32;
        let is = |&side: &u32| {
            let line = AxisLine {
                from: [20.0, 50.0, 11.0],
                to: [20.0, 50.0, -10.0],
                except: all.clone().filter(|&face| face != side).collect(),
            };
            let near = nearest_faces(&part.shape, &[line]).unwrap()[0].unwrap();
            (near.distance - far).abs() < 1e-5
        };
        sides(part).into_iter().filter(is).collect()
    };
    let base = Part::block([-80.0, 0.0, -30.0], [200.0, 200.0, 20.0]).bored(at, 5.5, -31.0, -9.0);
    let reach = |top: &Part| {
        let parts = [top, &base];
        let walls = [
            vec![wall(0, top.round(at, 5.5))],
            vec![wall(1, base.round(at, 5.5))],
        ];
        let stack = &read(&parts, &walls, 10.0, false).unwrap()[0];
        assert_eq!(thicknesses(stack), [mm(21.0), mm(20.0)]);
        let its = first_reach(&parts, stack);
        (width(&its), its.from)
    };
    let spotted = bar_across.bored(at, 9.0, 11.0, 16.0);
    let ((edge, across), from) = reach(&spotted);
    assert!(
        near(edge, 9.055_385) && near(across, 18.110_770),
        "{edge:?}"
    );
    // The upper piece, 2.125 nearer than the lower, which ends at the flat under the bar.
    let (upper, lower) = (so_far(&spotted, 9.055_385), so_far(&spotted, 11.180_340));
    assert_eq!((upper.len(), lower.len()), (1, 1), "{:?}", sides(&spotted));
    assert_eq!(from, Bound::Face(upper[0]));
    let milled = Part::rod([20.0, 0.0, 0.0], [20.0, 200.0, 0.0], 15.0)
        .less(&Part::block([0.0, -1.0, -16.0], [40.0, 202.0, 6.0]).shape)
        .less(&Part::block([0.0, -1.0, 11.0], [40.0, 202.0, 6.0]).shape)
        .bored(at, 5.5, -11.0, 16.0);
    // Its sides either way are as near, √(15² − 11²), so it's the first of those by number;
    // and never the lower piece, 0.982 farther, though that's numbered before both.
    let (upper, lower) = (so_far(&milled, 10.198_039), so_far(&milled, 11.180_340));
    assert_eq!((upper.len(), lower.len()), (2, 1), "{:?}", sides(&milled));
    assert!(lower[0] < upper[0] && upper[0] < upper[1]);
    let as_near = (mm(10.198_039), mm(20.396_078));
    assert_eq!(reach(&milled), (as_near, Bound::Face(upper[0])));

    // A half-round cap, 40 in radius, its screw 25 off its middle, spotfaced 20 across down to
    // 19, where the round is √(40² − 35²) = 19.3649 up at the cut's low side.
    let cap = Part::rod([-5.0, -20.0, 0.0], [-5.0, 60.0, 0.0], 40.0)
        .less(&Part::block([-60.0, -30.0, -50.0], [120.0, 100.0, 50.0]).shape)
        .bored(AT, 5.5, -1.0, 41.0)
        .bored(AT, 10.0, 19.0, 41.0);
    let under = Part::block([-60.0, -30.0, -20.0], [140.0, 100.0, 20.0]).bored(AT, 5.5, -21.0, 1.0);
    let stack = one(&[(&cap, 5.5), (&under, 5.5)], 10.0, false).unwrap();
    assert_eq!(stack.plates[0].thickness, mm(19.0));
    let reach = first_reach(&[&cap, &under], &stack);
    assert!(near(reach.edge, 10.006_656), "{reach:?}");
    // Cut along its seam, so its side is one piece.
    assert_eq!(sides(&cap).len(), 1);
    assert_eq!(reach.from, Bound::Face(sides(&cap)[0]));
}

#[test]
fn a_spotface_in_a_rounded_crown_is_a_seat_and_the_crown_an_edge() {
    // A boss 24 across and 30 up, its rim rounded by 5, spotfaced 18 across at 28: the crown is
    // 25 + √(5² − 2²) = 29.5826 up there, and goes back down from it.
    let boss = Part::rod([20.0, 20.0, 0.0], [20.0, 20.0, 30.0], 12.0);
    let boss = eased(&boss, 12.0, 30.0, 5.0)
        .bored(AT, 5.5, -1.0, 31.0)
        .bored(AT, 9.0, 28.0, 31.0);
    let base = bar(-12.0, 0.0, 5.5);
    let stack = one(&[(&boss, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(28.0), mm(12.0)]);
    assert_eq!(stack.head.parts, [hole_part(18.0, 18.0, 1.582_576)]);
    // √(9² + 1.582576²), where the boss itself is 12.
    let reach = first_reach(&[&boss, &base], &stack);
    assert_eq!(width(&reach), (mm(9.138_082), mm(18.276_164)));
    // A plate that goes √(40² + 20²) from the screw has nothing flat there to lie on, and it's
    // the crown that says so.
    let lid = bar(30.0, 40.0, 5.5);
    let found = one(&[(&lid, 5.5), (&boss, 5.5)], 10.0, false).unwrap_err();
    let crown = Fault::TooWide {
        wall: wall(1, boss.round(AT, 5.5)),
        side: Side::Head,
        face: boss.face(|face| matches!(face.surface, Surface::Torus { .. })),
        floor: mm(18.0),
        reaches: Some(mm(44.721_360)),
    };
    assert_eq!(found, [crown]);
}

#[test]
fn where_the_two_flat_faces_a_hole_opens_in_meet_is_the_plates_edge() {
    // A wedge whose top falls at 30° to its underside, 10 thick at the hole, spotfaced to
    // leave 4; its other sides are 30 off, and its toe 10 / tan 30°.
    let fall = 3f64.sqrt() / 3.0;
    let wedge = across(&[
        [-10.0, 0.0],
        [20.0 + 10.0 / fall, 0.0],
        [-10.0, 10.0 + 30.0 * fall],
    ]);
    // From y = 0 to 40, so widened to be 30 off either side.
    let wide = |part: Part| {
        let ends = [-10.0, 10.0].map(|by| translate(&part.shape, [0.0, by, 0.0]).unwrap().shape);
        part.and(&ends[0]).and(&ends[1])
    };
    let wedge = wide(wedge)
        .bored(AT, 5.5, -1.0, 40.0)
        .bored(AT, 9.0, 4.0, 40.0);
    let base = Part::block([-10.0, -10.0, -12.0], [70.0, 60.0, 12.0]).bored(AT, 5.5, -13.0, 1.0);
    let stack = one(&[(&wedge, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(12.0)]);
    let reach = first_reach(&[&wedge, &base], &stack);
    assert_eq!(width(&reach), (mm(17.320_508), mm(34.641_016)));
    assert_at(reach.at, [37.320_508_075_688_77, 20.0, 0.0]);
    let Bound::Edge(toe) = reach.from else {
        panic!("{reach:?}")
    };
    let toe = &wedge.description.edges[toe as usize - 1];
    assert!(toe.curve.is_straight());
    for end in [toe.start, toe.end] {
        assert!((end[0] - 37.320_508_075_688_77).abs() < 1e-9 && end[2].abs() < 1e-9);
    }
    // With a side as far off, to the nanometre, it's the side.
    let side = 20.0 - 17.320_508;
    let cut = Part::block([-20.0, -20.0, -1.0], [100.0, 20.0 + side, 60.0]);
    let wedge = wedge.less(&cut.shape);
    let stack = one(&[(&wedge, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    let reach = first_reach(&[&wedge, &base], &stack);
    assert_eq!(width(&reach), (mm(17.320_508), mm(34.641_016)));
    assert_eq!(reach.from, Bound::Face(wedge.flat(1, side)));
}

#[test]
fn what_a_neighbour_is_tapped_into_is_an_edge_as_it_was_before() {
    // A housing with a bore 20 across along y, a screw 25 from the bore's middle; then another
    // joint's screw tapped down into the bore.
    let (ours, theirs) = ([55.0, 30.0], [30.0, 30.0]);
    let housing = |also: bool| {
        let housing = Part::block([0.0; 3], [80.0, 60.0, 40.0])
            .less(&rod([30.0, -1.0, 15.0], [30.0, 61.0, 15.0], 10.0))
            .bored(ours, 5.5, -1.0, 41.0);
        if also {
            housing.bored(theirs, 3.4, 15.0, 41.0)
        } else {
            housing
        }
    };
    let under = Part::block([35.0, 10.0, -20.0], [40.0, 40.0, 20.0]).bored(ours, 5.5, -21.0, 1.0);
    let lid = Part::block([20.0, 20.0, 40.0], [20.0, 20.0, 10.0]).bored(theirs, 4.5, 39.0, 51.0);
    let bore = |part: &Part| {
        part.face(|face| {
        matches!(face.surface, Surface::Cylinder { radius, .. } if (radius - 10.0).abs() < 1e-9)
    })
    };
    for also in [false, true] {
        let housing = housing(also);
        let parts = [&housing, &under, &lid];
        let walls = |n: usize, at, radius| vec![wall(n, parts[n].round(at, radius))];
        let entries = [walls(0, ours, 5.5), walls(1, ours, 5.5)];
        let stack = &read(&parts, &entries, 10.0, false).unwrap()[0];
        let mut holes: Vec<Hole> = stack.holes().cloned().collect();
        if also {
            let entries = [walls(2, theirs, 4.5), walls(0, theirs, 3.4)];
            let other = &read(&parts, &entries, 8.0, true).unwrap()[0];
            holes.extend(other.holes().cloned());
            // It comes out in the bore, which is no part of it.
            assert!(!tapped(other).hole.own.contains(&bore(&housing)));
        }
        let holes: Vec<&Hole> = holes.iter().collect();
        let reach = reaches(&parts, stack, &holes)[0];
        // 25 − 10 off, level with the bore's middle; and the other screw, 25 off, is less than
        // twice that.
        assert_eq!(reach.edge, mm(15.0), "{also}");
        assert_at(reach.at, [40.0, 30.0, 15.0]);
        let narrowed = match also {
            false => (mm(30.0), Bound::Face(bore(&housing))),
            true => (mm(25.0), Bound::Screw(wall(0, housing.round(theirs, 3.4)))),
        };
        assert_eq!((reach.width, reach.from), narrowed);
    }

    // A block with a channel 16 across along y = 20 in the face the plates press on, 6 from a
    // tapped hole; and another tapped up into the channel from below.
    let (ours, theirs) = ([50.0, 34.0], [20.0, 20.0]);
    let block = Part::block([0.0; 3], [100.0, 60.0, 20.0])
        .less(&rod([-1.0, 20.0, 20.0], [101.0, 20.0, 20.0], 8.0))
        .bored(ours, 2.1, 5.0, 21.0)
        .bored(theirs, 3.4, -1.0, 13.0);
    let over = Part::block([40.0, 29.0, 20.0], [20.0, 20.0, 5.0]).bored(ours, 2.75, 19.0, 26.0);
    let below = Part::block([0.0, 0.0, -10.0], [40.0, 40.0, 10.0]).bored(theirs, 4.5, -11.0, 1.0);
    let parts = [&block, &over, &below];
    let walls = |n: usize, at, radius| vec![wall(n, parts[n].round(at, radius))];
    let entries = [walls(1, ours, 2.75), walls(0, ours, 2.1)];
    let ours = &read(&parts, &entries, 5.0, true).unwrap()[0];
    let entries = [walls(2, theirs, 4.5), walls(0, theirs, 3.4)];
    let theirs = &read(&parts, &entries, 8.0, true).unwrap()[0];
    let alone: Vec<&Hole> = ours.holes().collect();
    let both: Vec<&Hole> = ours.holes().chain(theirs.holes()).collect();
    for holes in [alone, both] {
        let reach = tapped_reach(&parts, tapped(ours), &holes);
        assert_eq!(width(&reach), (mm(6.0), mm(12.0)));
    }

    // The channel along the block's underside, and the block clamped to a plate over it.
    let (ours, theirs) = ([50.0, 34.0], [20.0, 20.0]);
    let block = Part::block([0.0; 3], [100.0, 60.0, 20.0])
        .less(&rod([-1.0, 20.0, 0.0], [101.0, 20.0, 0.0], 8.0))
        .bored(ours, 2.75, -1.0, 21.0)
        .bored(theirs, 3.4, 7.0, 21.0);
    let under = Part::block([40.0, 29.0, -5.0], [20.0, 20.0, 5.0]).bored(ours, 2.75, -6.0, 1.0);
    let over = Part::block([0.0, 0.0, 20.0], [40.0, 40.0, 10.0]).bored(theirs, 4.5, 19.0, 31.0);
    let parts = [&block, &under, &over];
    let walls = |n: usize, at, radius| vec![wall(n, parts[n].round(at, radius))];
    let entries = [walls(0, ours, 2.75), walls(1, ours, 2.75)];
    let ours = &read(&parts, &entries, 5.0, false).unwrap()[0];
    let entries = [walls(2, theirs, 4.5), walls(0, theirs, 3.4)];
    let theirs = &read(&parts, &entries, 8.0, true).unwrap()[0];
    let alone: Vec<&Hole> = ours.holes().collect();
    let both: Vec<&Hole> = ours.holes().chain(theirs.holes()).collect();
    for holes in [alone, both] {
        let reach = reaches(&parts, ours, &holes)[0];
        assert_eq!(width(&reach), (mm(6.0), mm(12.0)));
    }
}

#[test]
fn every_part_of_a_hole_in_its_plates_thickness_is_said() {
    let base = bar(0.0, 12.0, 5.5);
    let below = |cover: &Part| {
        let stack = one(&[(cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
        assert_eq!(thicknesses(&stack), [mm(12.0), mm(12.0)]);
        let [above, below] = stack.plates[0].parts.clone();
        assert_eq!((above, &stack.head.parts), (vec![], &vec![]));
        below
    };
    // A relief drilled 2 deep where the plates meet, its floor the drill's cone of 118° up to
    // the wall: 3.5 / tan 59° high for one 18 across, 7.978 / tan 59° for one 26.956.
    let drilled = |across: f64, up: f64| {
        bar(12.0, 24.0, 5.5)
            .bored(AT, across / 2.0, 11.0, 14.0)
            .less(&cone(AT, (14.0, across / 2.0), (14.0 + up, 5.5)))
    };
    assert_eq!(
        below(&drilled(18.0, 2.103_012)),
        [hole_part(11.0, 18.0, 2.103_012), hole_part(18.0, 18.0, 2.0)]
    );
    assert_eq!(
        below(&drilled(26.956, 4.793_666)),
        [
            hole_part(11.0, 26.956, 4.793_666),
            hole_part(26.956, 26.956, 2.0)
        ]
    );
    // A countersink of 90° that faces the other plate.
    let sunk = bar(12.0, 24.0, 5.5).less(&cone(AT, (12.0, 11.0), (17.5, 5.5)));
    assert_eq!(below(&sunk), [hole_part(11.0, 22.0, 5.5)]);

    // A chamfer 1 by 45° under the floor the head sits on is the plate's, and what's past the
    // floor the seat's.
    let sunk =
        bar(12.0, 32.0, 5.5)
            .bored(AT, 9.0, 21.4, 33.0)
            .less(&cone(AT, (20.4, 5.5), (21.4, 6.5)));
    let stack = one(&[(&sunk, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(9.4), mm(12.0)]);
    assert_eq!(stack.head.inner, mm(13.0));
    assert_eq!(
        stack.plates[0].parts,
        [vec![hole_part(11.0, 13.0, 1.0)], vec![]]
    );
    assert_eq!(stack.head.parts, [hole_part(18.0, 18.0, 10.6)]);

    // And the same under a nut.
    let turned =
        bar(-8.0, 12.0, 5.5)
            .bored(AT, 9.0, -9.0, 2.6)
            .less(&cone(AT, (2.6, 6.5), (3.6, 5.5)));
    let top = bar(12.0, 20.0, 5.5);
    let stack = one(&[(&top, 5.5), (&turned, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(9.4)]);
    assert_eq!(
        stack.plates[1].parts,
        [vec![], vec![hole_part(11.0, 13.0, 1.0)]]
    );
    let Foot::Nut(nut) = &stack.foot else {
        panic!("{:?}", stack.foot)
    };
    assert_eq!(
        (nut.inner, &nut.parts),
        (mm(13.0), &vec![hole_part(18.0, 18.0, 10.6)])
    );
}

#[test]
fn two_lengths_of_a_wall_with_a_cavity_between_them_are_one_wall() {
    // A ball 30 across cut about the hole at the middle of a block 40 thick: its rims are
    // √(15² − 5.5²) = 13.955286 either side of it. The hole runs along z, or along y, where the
    // ball's own poles aren't on it.
    let base = bar(-12.0, 0.0, 5.5);
    let block = bar(0.0, 40.0, 5.5).less(&ball([20.0, 20.0, 20.0], 15.0));
    let high = |face: &u32| block.description.faces[*face as usize - 1].centroid[2];
    let mut lengths = block.rounds(AT, 5.5);
    lengths.sort_by(|a, b| high(b).total_cmp(&high(a)));
    let [upper, lower] = lengths[..] else {
        panic!("{lengths:?}")
    };
    let parts = [&block, &base];
    let under = Entry::Walls(vec![wall(1, base.round(AT, 5.5))]);
    let stack = |listed: Entry| read_listed(&parts, &[listed, under.clone()], 10.0, false);
    // Each place is rounded from the head's seat, so the ball is 33.955286 less 6.044714.
    let past = vec![
        hole_part(11.0, 30.0, 27.910_572),
        hole_part(11.0, 11.0, 6.044_714),
    ];
    let both = vec![wall(0, upper), wall(0, lower)];
    for (listed, sides) in [
        (Entry::Walls(vec![wall(0, upper)]), [vec![], past.clone()]),
        (Entry::Walls(vec![wall(0, lower)]), [past.clone(), vec![]]),
        (Entry::Feature(both.clone()), [vec![], past]),
    ] {
        let stacks = stack(listed).unwrap();
        assert_eq!(stacks.len(), 1);
        assert_eq!(thicknesses(&stacks[0]), [mm(40.0), mm(12.0)]);
        assert_eq!(stacks[0].plates[0].parts, sides);
        assert_eq!(first_reach(&parts, &stacks[0]).edge, mm(20.0));
    }
    let found = stack(Entry::Walls(both.clone())).unwrap_err().faults;
    assert_eq!(found, [Fault::Twice([both[0], both[1]])]);

    // Along y, from y = 0 to 40.
    let along = |from: f64, to: f64| rod([20.0, from, 20.0], [20.0, to, 20.0], 5.5);
    let block = Part::block([0.0; 3], [60.0, 40.0, 40.0])
        .less(&along(-1.0, 41.0))
        .less(&ball([20.0; 3], 15.0));
    let base = Part::block([0.0, 40.0, 0.0], [60.0, 12.0, 40.0]).less(&along(39.0, 53.0));
    let walls = |part: &Part| -> Vec<u32> {
        let faces = (1u32..).zip(&part.description.faces);
        let walls = faces.filter(|(_, face)| matches!(face.surface, Surface::Cylinder { .. }));
        walls.map(|(face, _)| face).collect()
    };
    let listed = [
        Entry::Feature(
            walls(&block)
                .into_iter()
                .map(|face| wall(0, face))
                .collect(),
        ),
        Entry::Walls(vec![wall(1, walls(&base)[0])]),
    ];
    let stacks = read_listed(&[&block, &base], &listed, 10.0, false).unwrap();
    assert_eq!(thicknesses(&stacks[0]), [mm(40.0), mm(12.0)]);
    let parts = stacks[0].plates[0].parts.concat();
    assert_eq!(
        parts,
        [
            hole_part(11.0, 30.0, 27.910_572),
            hole_part(11.0, 11.0, 6.044_714)
        ]
    );
}

#[test]
fn a_hole_relieved_in_its_middle_is_one_hole() {
    // 11 across through a block 40 thick, and 14 across from 10 to 30 up, as long screws' holes
    // are: whichever length of it is listed, and both.
    let block = bar(0.0, 40.0, 5.5).bored(AT, 7.0, 10.0, 30.0);
    let base = bar(-12.0, 0.0, 5.5);
    let high = |face: &u32| block.description.faces[*face as usize - 1].centroid[2];
    let mut lengths = block.rounds(AT, 5.5);
    lengths.sort_by(|a, b| high(b).total_cmp(&high(a)));
    let both: Vec<Wall> = lengths.into_iter().map(|face| wall(0, face)).collect();
    let [upper, lower] = both[..] else {
        panic!("{both:?}")
    };
    let past = vec![hole_part(14.0, 14.0, 20.0), hole_part(11.0, 11.0, 10.0)];
    for (listed, parts) in [
        (Entry::Walls(vec![upper]), [vec![], past.clone()]),
        (Entry::Walls(vec![lower]), [past.clone(), vec![]]),
        (Entry::Feature(both.clone()), [vec![], past]),
    ] {
        let listed = [listed, Entry::Walls(vec![wall(1, base.round(AT, 5.5))])];
        let stacks = read_listed(&[&block, &base], &listed, 10.0, false).unwrap();
        assert_eq!(stacks.len(), 1);
        assert_eq!(thicknesses(&stacks[0]), [mm(40.0), mm(12.0)]);
        assert_eq!(stacks[0].plates[0].parts, parts);
        // Its head is on the top, and never on the relief's own floor, inside.
        let head = &stacks[0].head;
        assert_eq!((head.face, &head.parts), (block.flat(2, 40.0), &vec![]));
        // The floors either end of the relief are the hole's own.
        let own = &stacks[0].plates[0].hole.own;
        for face in [
            block.flat(2, 10.0),
            block.flat(2, 30.0),
            upper.face,
            lower.face,
        ] {
            assert!(own.contains(&face), "{face} of {own:?}");
        }
    }
    // Relieved narrower than its wall, by a bush in it, it ends there.
    let bush = Part::rod([20.0, 20.0, 10.0], [20.0, 20.0, 30.0], 5.5).bored(AT, 5.0, 9.0, 31.0);
    let block = bar(0.0, 40.0, 5.5).and(&bush.shape);
    let walls = block.rounds(AT, 5.5).into_iter().map(|face| wall(0, face));
    let listed = [
        Entry::Walls(vec![
            walls.max_by_key(|wall| nm_up(&block, wall.face)).unwrap(),
        ]),
        Entry::Walls(vec![wall(1, base.round(AT, 5.5))]),
    ];
    let found = read_listed(&[&block, &base], &listed, 9.0, false).unwrap_err();
    assert!(
        matches!(found.faults[..], [Fault::Closed { face, side: Side::Nut, .. }] if face == block.flat(2, 30.0)),
        "{found:?}"
    );
}

#[test]
fn a_groove_in_a_counterbores_wall_leaves_its_head_on_the_floor() {
    // Sunk 18 across and 10.6 deep, a snap ring's groove 19.6 across and 1.2 wide in its wall.
    let sunk = bar(0.0, 20.0, 5.5)
        .bored(AT, 9.0, 9.4, 21.0)
        .bored(AT, 9.8, 17.0, 18.2);
    let base = bar(-12.0, 0.0, 5.5);
    let stack = one(&[(&sunk, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(9.4), mm(12.0)]);
    let head = &stack.head;
    assert_eq!((head.face, head.room), (sunk.flat(2, 9.4), Some(mm(18.0))));
    let parts = [
        hole_part(18.0, 18.0, 7.6),
        hole_part(19.6, 19.6, 1.2),
        hole_part(18.0, 18.0, 1.8),
    ];
    assert_eq!(head.parts, parts);
}

#[test]
fn a_groove_round_a_hole_is_as_wide_as_its_floor() {
    // Half round, 2 deep, at the middle of a plate 20 thick: 15 across, 4 long, 8 from either
    // end.
    let groove = make(&Primitive::Torus {
        major_radius: 5.5,
        minor_radius: 2.0,
    });
    let groove = translate(&groove.unwrap(), [20.0, 20.0, 10.0])
        .unwrap()
        .shape;
    let grooved = bar(0.0, 20.0, 5.5).less(&groove);
    let base = bar(-12.0, 0.0, 5.5);
    let walls = grooved.rounds(AT, 5.5);
    let listed = [
        Entry::Feature(walls.into_iter().map(|face| wall(0, face)).collect()),
        Entry::Walls(vec![wall(1, base.round(AT, 5.5))]),
    ];
    let stacks = read_listed(&[&grooved, &base], &listed, 10.0, false).unwrap();
    assert_eq!(thicknesses(&stacks[0]), [mm(20.0), mm(12.0)]);
    let parts = stacks[0].plates[0].parts.concat();
    assert_eq!(
        parts,
        [hole_part(11.0, 15.0, 4.0), hole_part(11.0, 11.0, 8.0)]
    );
}

#[test]
fn a_relief_eased_at_its_ends_is_as_long_as_its_hole() {
    // 11 across through 40, and 14 across from 12 to 28 up, a cone 2 long to it at either end.
    let base = bar(-12.0, 0.0, 5.5);
    let eased = bar(0.0, 40.0, 5.5)
        .bored(AT, 7.0, 12.0, 28.0)
        .less(&cone(AT, (10.0, 5.5), (12.0, 7.0)))
        .less(&cone(AT, (28.0, 7.0), (30.0, 5.5)));
    let past = vec![
        hole_part(11.0, 14.0, 2.0),
        hole_part(14.0, 14.0, 16.0),
        hole_part(14.0, 14.0, 2.0),
        hole_part(11.0, 11.0, 10.0),
    ];
    let read = |part: &Part, face: u32| {
        let walls = [vec![wall(0, face)], vec![wall(1, base.round(AT, 5.5))]];
        read(&[part, &base], &walls, 10.0, false)
    };
    let lengths = eased.rounds_down(AT, 5.5);
    assert_eq!(lengths.len(), 2);
    for (face, parts) in [
        (lengths[0], [vec![], past.clone()]),
        (lengths[1], [past, vec![]]),
    ] {
        let stack = read(&eased, face).unwrap().remove(0);
        assert_eq!(thicknesses(&stack), [mm(40.0), mm(12.0)]);
        assert_eq!(stack.plates[0].parts, parts);
        assert_eq!(
            (stack.head.face, stack.head.over),
            (eased.flat(2, 40.0), None)
        );
    }

    // A port 4 across from its side, that breaks the end of a relief: from the length of the
    // wall under that, what's in the way is the port, and never the relief's end, which leaves
    // the screw its way; nor does a head sit in the relief, though it would go in one that
    // wide. The same where the end is a cone; and listed by both its lengths, it's in two.
    let square = bar(0.0, 40.0, 5.5).bored(AT, 7.0, 10.0, 30.0);
    let half =
        bar(0.0, 40.0, 5.5)
            .bored(AT, 7.0, 10.0, 28.0)
            .less(&cone(AT, (28.0, 7.0), (30.0, 5.5)));
    for (what, part, port) in [
        ("square", &square, 30.0),
        ("eased", &eased, 29.0),
        ("eased at one end", &half, 29.0),
    ] {
        let part = part.less(&rod([20.0, 20.0, port], [61.0, 20.0, port], 2.0));
        let its = part.face(|face| {
            matches!(&face.surface, Surface::Cylinder { radius, .. } if (radius - 2.0).abs() < 1e-9)
        });
        let lengths = part.rounds_down(AT, 5.5);
        let [upper, lower] = lengths[..] else {
            panic!("{what}: {lengths:?}")
        };
        for (face, side) in [(upper, Side::Nut), (lower, Side::Head)] {
            let uneven = Fault::NotFlat {
                wall: wall(0, face),
                side,
                face: its,
            };
            let listed = [face, base.round(AT, 5.5)];
            let listed = [0, 1].map(|body| Entry::Walls(vec![wall(body, listed[body])]));
            for head in [15.0, 13.0] {
                let found = read_across(&[&part, &base], &listed, 10.0, head, Some(15.0));
                let faults = found.unwrap_err().faults;
                assert_eq!(faults, slice::from_ref(&uneven), "{what} {head}");
            }
        }
        let both = vec![wall(0, upper), wall(0, lower)];
        let listed = [
            Entry::Feature(both.clone()),
            Entry::Walls(vec![wall(1, base.round(AT, 5.5))]),
        ];
        let found = read_listed(&[&part, &base], &listed, 10.0, false).unwrap_err();
        assert_eq!(found.faults, [Fault::Split(both)], "{what}");
    }
}

#[test]
fn a_ledge_or_a_rib_partway_down_a_hole_closes_it() {
    // A half-moon 2 high at the middle of a hole 11 across through 40, its straight side 2 off
    // the axis: a screw 10 across is stopped by it from either end.
    let ledge = Part::block([10.0, 10.0, 19.0], [8.0, 20.0, 2.0]);
    let ledged = bar(0.0, 40.0, 5.5).and(&ledge.shape);
    let base = bar(-12.0, 0.0, 5.5);
    let closed = |wall: Wall, face: u32| Fault::Closed {
        wall,
        side: Side::Head,
        face,
    };
    let its = wall(0, ledged.rounds(AT, 5.5)[0]);
    let walls = [vec![its], vec![wall(1, base.round(AT, 5.5))]];
    let found = read(&[&ledged, &base], &walls, 10.0, false).unwrap_err();
    assert_eq!(found.faults, [closed(its, ledged.flat(2, 19.0))]);
    // And a rib 2 wide right across a tapped one, 10.5 down: it stands in the one wall on both
    // its sides, so no screw goes in past it.
    let lid = lid();
    let rib = Part::block([15.0, 19.0, -22.5], [10.0, 2.0, 2.0]);
    let ribbed = blind(40.0, 24.0).and(&rib.shape);
    let its = wall(1, ribbed.rounds(AT, 3.4)[0]);
    let walls = [vec![wall(0, lid.round(AT, 4.5))], vec![its]];
    let found = read(&[&lid, &ribbed], &walls, 8.0, true).unwrap_err();
    assert_eq!(found.faults, [closed(its, ribbed.flat(2, -22.5))]);
    // A pocket 3 wide cut in the hole's side partway has a flat end that faces up it and one
    // that faces down, and neither is in a screw's way.
    let pocket = Part::block([25.0, 18.5, 10.0], [3.0, 3.0, 20.0]);
    let cut = bar(0.0, 40.0, 5.5).less(&pocket.shape);
    let stack = one(&[(&cut, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(40.0), mm(12.0)]);
}

#[test]
fn a_ledge_with_rounded_roots_closes_a_hole_as_a_plain_one_does() {
    // The half-moons of the test above, in a hole 11 across through 40 and in one tapped 6.8
    // across and 30 deep: each 19 to 21 down with its straight side 2 off the axis, so it
    // reaches 3.5 and 1.4 from the wall. Its roots are rounded by 0.5, which OCCT makes rings;
    // one of half the hole's radius or more it makes another kind of face, which isn't seen.
    let rounded_under = |part: &Part, level: f64| {
        part.face(|face| matches!(face.surface, Surface::Torus { .. }) && face.centroid[2] < level)
    };
    let closed = |wall: Wall, face: u32| Fault::Closed {
        wall,
        side: Side::Head,
        face,
    };
    let base = bar(-12.0, 0.0, 5.5);
    let half_moon =
        |low: f64, radius: f64| ledge([10.0, 10.0, low], [8.0, 20.0, 2.0], radius, 0.5).unwrap();
    let ledged = bar(0.0, 40.0, 5.5).and(&half_moon(19.0, 5.5));
    let its = wall(0, ledged.rounds(AT, 5.5)[0]);
    let walls = [vec![its], vec![wall(1, base.round(AT, 5.5))]];
    let found = read(&[&ledged, &base], &walls, 10.0, false).unwrap_err();
    let under = rounded_under(&ledged, 20.0);
    assert_eq!(found.faults, [closed(its, under)]);
    let lid = lid();
    let ledged = blind(40.0, 30.0).and(&half_moon(-31.0, 3.4));
    let its = lengths(&ledged)[0];
    let walls = [vec![wall(0, lid.round(AT, 4.5))], vec![its]];
    let found = read(&[&lid, &ledged], &walls, 8.0, true).unwrap_err();
    let under = rounded_under(&ledged, -30.0);
    assert_eq!(found.faults, [closed(its, under)]);
    // One 2 high over half of a flat bottom 16 down closes it where its root starts.
    let over = ledge([10.0, 10.0, -26.0], [10.0, 20.0, 2.0], 3.4, 0.5).unwrap();
    let (to, end) = ends(&blind(30.0, 16.0).and(&over));
    assert!(near(to, 13.5) && is_closed_at(end, 13.5), "{to:?} {end:?}");
}

/// What of a ball of `radius` is over `level`, or under it, its middle at [`AT`] and `up`; the
/// ball turned about a line across the hole, so that neither its seam nor its poles are there.
fn cap(up: f64, radius: f64, level: f64, is_over: bool) -> Shape {
    let half = FaceRegions {
        plane: SketchPlane::Xy,
        regions: vec![Region {
            outer: vec![
                Curve::Line {
                    start: [-radius, 0.0],
                    end: [radius, 0.0],
                },
                Curve::Arc {
                    center: [0.0, 0.0],
                    start: [radius, 0.0],
                    end: [-radius, 0.0],
                    radius,
                    start_angle: 0.0,
                    end_angle: PI,
                },
            ],
            holes: vec![],
        }],
    };
    let across = Axis {
        origin: [0.0; 3],
        direction: [1.0, 0.0, 0.0],
    };
    let ball = revolution(&make_faces(&half).unwrap().shape, &across, 0.0, TAU).unwrap();
    let ball = Part::of(translate(&ball.shape, [AT[0], AT[1], up]).unwrap());
    let low = if is_over { level - 100.0 } else { level };
    let rest = Part::block([-100.0, -100.0, low], [200.0, 200.0, 100.0]);
    ball.less(&rest.shape).shape
}

#[test]
fn a_bottom_that_rises_into_its_hole_refuses_it_and_no_other_does() {
    let lid = lid();
    let screw = |base: &Part, is_tapped: bool| {
        let walls = [wall(0, lid.round(AT, 4.5)), lengths(base)[0]];
        let (diameter, walls) = (
            if is_tapped { 8.0 } else { 6.0 },
            walls.map(|wall| vec![wall]),
        );
        read(&[&lid, base], &walls, diameter, is_tapped)
    };
    // 6.8 across and 16 deep. From the edge of its bottom a cone rises 5 to a point, which a
    // screw meets 11 down; or a dome of radius 4, which it meets 4 − √(4² − 3.4²) = 1.893 up.
    // An oil hole across the foot of either leaves it there.
    let flat = || blind(30.0, 16.0);
    let deep = (4f64 * 4.0 - 3.4 * 3.4).sqrt();
    let pointed = flat().and(&cone(AT, (-26.0, 3.4), (-21.0, 0.0)));
    let domed = flat().and(&cap(-26.0 - deep, 4.0, -26.0, true));
    let oil = rod([-1.0, 20.0, -26.0], [61.0, 20.0, -26.0], 1.0);
    for base in [&pointed, &domed, &pointed.less(&oil), &domed.less(&oil)] {
        let is_it = |face: &FaceDescription| {
            matches!(face.surface, Surface::Cone { .. } | Surface::Sphere { .. })
        };
        let faces = &base.description.faces;
        let first = faces.iter().position(is_it).unwrap();
        for is_tapped in [true, false] {
            let closed = Fault::Closed {
                wall: lengths(base)[0],
                side: Side::Head,
                face: u32::try_from(first + 1).unwrap(),
            };
            let found = screw(base, is_tapped).unwrap_err();
            assert_eq!(found.faults, [closed]);
        }
    }

    // One that rises by a hundredth, all round, to a flat 6 across is none, and the thread is
    // whole to it, 16 down. By 0.0102 it refuses the hole.
    let risen = |by: f64| flat().and(&cone(AT, (-26.0, 3.4), (-26.0 + by, 3.0)));
    assert_eq!(ends(&risen(0.01)).0, mm(16.0));
    let found = screw(&risen(0.0102), true).unwrap_err().faults;
    let is_it = matches!(found[..], [Fault::Closed { side, .. }] if side == Side::Head);
    assert!(is_it, "{found:?}");

    // What bottoms are drilled and turned with: flat, a drill's point, a corner rounded by 1, a
    // ball's end, and a pilot 5 across that goes on by a chamfer. Each closes it 16 down, with
    // the mouth chamfered to 8.2 across or not.
    let bottoms = [
        flat(),
        flat().less(&cone(AT, (-28.0, 0.0), (-26.0, 3.4))),
        eased(&blind(30.0, 17.0), 3.4, -27.0, 1.0),
        flat().less(&cap(-26.0 + deep, 4.0, -26.0, false)),
        flat()
            .less(&cone(AT, (-26.9, 2.5), (-26.0, 3.4)))
            .bored(AT, 2.5, -31.0, -26.5),
    ];
    let mouth = cone(AT, (-10.7, 3.4), (-9.0, 5.1));
    for (n, plain) in bottoms.iter().enumerate() {
        for base in [plain, &plain.less(&mouth)] {
            let (to, end) = ends(base);
            assert_eq!(to, mm(16.0), "{n}");
            assert!(is_closed_at(end, 16.0), "{n}: {end:?}");
        }
    }

    // And one tapped right through a block whose far side is a ball's, 60 in radius about a
    // place on the axis, and falls away from its mouth: it opens there, 39.904 down, a slot 2
    // wide and 2 deep across that mouth or not.
    let block = || Part::block([0.0, 0.0, -60.0], [40.0, 40.0, 50.0]);
    let round = block().less(&block().less(&ball([20.0, 20.0, 10.0], 60.0)).shape);
    let crowned = round.bored(AT, 3.4, -61.0, -9.0);
    let slot = Part::block([19.0, -1.0, -61.0], [2.0, 42.0, 13.0]);
    let mouth = (60f64 * 60.0 - 3.4 * 3.4).sqrt() - 20.0;
    for (base, at) in [(&crowned, mouth), (&crowned.less(&slot.shape), 38.0)] {
        let (to, end) = ends(base);
        assert!(near(to, at), "{to:?}, and it's {at}");
        assert!(
            matches!(end, HoleEnd::Open { at, .. } if at == to),
            "{end:?}"
        );
    }
}

#[test]
fn what_stands_in_a_counterbore_keeps_a_nut_off_its_floor() {
    // A plate 40 thick, its hole 9 across and 20 for the last 15. Two tabs 8 wide and 2 thick
    // stand out from the counterbore's wall, 10 apart: 1 in from its mouth, or 8 under its
    // floor, plain or with rounded roots. A nut 14.4 across can't pass them, and whether a
    // narrower one can isn't worked out.
    let lid = bar(0.0, 10.0, 4.5);
    let plain = bar(-40.0, 0.0, 4.5).bored(AT, 10.0, -41.0, -25.0);
    let screw = |base: &Part, across: f64| {
        let walls = [wall(0, lid.round(AT, 4.5)), wall(1, base.round(AT, 4.5))];
        let entries = walls.map(|wall| Entry::Walls(vec![wall]));
        read_across(&[&lid, base], &entries, 8.0, 12.0, Some(across))
    };
    let stacks = screw(&plain, 14.4).unwrap();
    let Foot::Nut(nut) = &stacks[0].foot else {
        panic!("{:?}", stacks[0].foot)
    };
    assert_eq!((nut.face, nut.inner), (plain.flat(2, -25.0), mm(9.0)));
    for (low, by) in [(-39.0, 0.0), (-35.0, 0.0), (-35.0, 0.5)] {
        let tab = |x: f64| ledge([x, 16.0, low], [7.0, 8.0, 2.0], 10.0, by).unwrap();
        let tabbed = plain.and(&tab(25.0)).and(&tab(8.0));
        for across in [14.4, 9.5] {
            let found = screw(&tabbed, across).unwrap_err().faults;
            let [Fault::Closed { wall, side, face }] = found[..] else {
                panic!("{low}, {by}: {found:?}")
            };
            assert_eq!((wall.body, side), (1, Side::Nut));
            // The top of one of them, or its root there.
            let up = tabbed.description.faces[face as usize - 1].centroid[2];
            assert!((low + 1.999..low + 2.001 + by).contains(&up), "{up}");
        }
    }
    // Level with the mouth and a hundredth thick, they're the end of the counterbore, 10 across:
    // that lets the narrower nut in to the floor, and not the wider. At 0.0102 they stand in it.
    let tabbed = |thick: f64| {
        let tab = |x: f64| Part::block([x, 16.0, -40.0], [7.0, 8.0, thick]).shape;
        plain.and(&tab(25.0)).and(&tab(8.0))
    };
    let thin = tabbed(0.01);
    let stacks = screw(&thin, 9.5).unwrap();
    let Foot::Nut(nut) = &stacks[0].foot else {
        panic!("{:?}", stacks[0].foot)
    };
    assert_eq!((nut.face, nut.inner), (thin.flat(2, -25.0), mm(9.0)));
    let found = screw(&thin, 14.4).unwrap_err().faults;
    let is_it = matches!(found[..], [Fault::TooWide { side, floor, .. }]
        if (side, floor) == (Side::Nut, mm(10.0)));
    assert!(is_it, "{found:?}");
    let found = screw(&tabbed(0.0102), 9.5).unwrap_err().faults;
    let is_it = matches!(found[..], [Fault::Closed { side, .. }] if side == Side::Nut);
    assert!(is_it, "{found:?}");
}

#[test]
fn a_bottom_that_comes_out_through_a_slope_is_still_the_bottom() {
    // An underside 26 down at the hole's middle that rises 0.57735 a millimetre toward x = 0, and
    // the hole 16 deep: half its flat bottom is there, its edge across the axis, and the slope
    // cuts the wall from 16 − 3.4 × 0.57735 down. The slope faces back up the hole, but it's under
    // the bottom wherever it's nearer the axis than the wall, so what's in the way is the bottom.
    let under = |x: f64| -26.0 - (x - 20.0) * libm::tan(PI / 6.0);
    let wedge = across(&[
        [0.0, under(0.0)],
        [60.0, under(60.0)],
        [60.0, -10.0],
        [0.0, -10.0],
    ]);
    let base = wedge.bored(AT, 3.4, -26.0, -9.0);
    let (to, end) = ends(&base);
    assert!(
        near(to, 14.037_009) && is_closed_at(end, 16.0),
        "{to:?} {end:?}"
    );
    let (lid, its) = (lid(), lengths(&base)[0]);
    let listed = [wall(0, lid.round(AT, 4.5)), its].map(|wall| Entry::Walls(vec![wall]));
    let found = read_across(&[&lid, &base], &listed, 6.0, 12.0, Some(13.0));
    let closed = Fault::Closed {
        wall: its,
        side: Side::Nut,
        face: base.flat(2, -26.0),
    };
    assert_eq!(found.unwrap_err().faults, [closed]);
}

/// A plate 100 across and 20 thick under [`lid`], a flat milled 40 off its middle, so its outline
/// is one arc of 286°. [`AT`] is 40 off that middle another way: seen from there the arc goes more
/// than half a turn to its middle.
fn milled_round() -> Part {
    let round = bar_of(
        [20.0, 60.0, -30.0],
        [20.0, 60.0, -10.0],
        50.0,
        [-1.0, 0.0, 0.0],
    );
    let milled = Part::block([-40.0, 0.0, -31.0], [20.0, 120.0, 22.0]);
    Part::of(round).less(&milled.shape)
}

#[test]
fn a_round_plates_outline_puts_no_face_across_a_hole_beside_it() {
    // It reads as a plate of straight sides does. A slot 2 wide and 12 long, 1 deep across the
    // hole's far mouth: tapped, it's whole for 19 and open there.
    let square = Part::block([0.0, 0.0, -30.0], [60.0, 40.0, 20.0]);
    let round = milled_round();
    let arcs = round.description.edges.iter();
    let arcs = arcs.filter(|edge| matches!(edge.curve, EdgeCurve::Circle { .. }));
    assert_eq!(arcs.count(), 2);
    let base = bar(-42.0, -30.0, 3.4);
    for (what, plate) in [("square", square), ("round", round)] {
        let slot = Part::block([14.0, 19.0, -31.0], [12.0, 2.0, 2.0]);
        let (to, end) = ends(&plate.bored(AT, 3.4, -31.0, -9.0).less(&slot.shape));
        let is_open = matches!(end, HoleEnd::Open { at, .. } if near(at, 19.0));
        assert!(near(to, 19.0) && is_open, "{what}: {to:?} {end:?}");
        // And 14 across for its first 8, a groove 2 wide, 24 long, and 1 deep across that mouth: a
        // head 12 across sits on the floor.
        let groove = Part::block([8.0, 19.0, -11.0], [24.0, 2.0, 2.0]);
        let sunk = plate
            .bored(AT, 3.4, -31.0, -9.0)
            .bored(AT, 7.0, -18.0, -9.0)
            .less(&groove.shape);
        let walls = [wall(0, sunk.round(AT, 3.4)), wall(1, base.round(AT, 3.4))];
        let listed = walls.map(|wall| Entry::Walls(vec![wall]));
        let stacks = read_across(&[&sunk, &base], &listed, 6.0, 12.0, Some(13.0)).unwrap();
        assert_eq!(stacks[0].head.face, sunk.flat(2, -18.0), "{what}");
    }
}

#[test]
fn a_round_plates_leaning_back_is_across_no_hole_beside_it() {
    // Those plates' backs lean, 15 thick at the hole's middle and rising 1 in 10 along x: so the
    // round one's outline there is an ellipse's arc. The hole's wall is whole to where the slope
    // first cuts it, 0.34 above its middle.
    let under = rod([26.0, 60.0, -85.0], [20.0, 60.0, -25.0], 100.0);
    let square = Part::block([0.0, 0.0, -30.0], [60.0, 40.0, 20.0]).less(&under);
    let round = milled_round().less(&under);
    let arcs = round.description.edges.iter();
    let arcs = arcs.filter(|edge| matches!(edge.curve, EdgeCurve::Ellipse { .. }));
    assert_eq!(arcs.count(), 1);
    // And a bar 200 across that leans by 45°, cut off level under the lid. Its end's outline is a
    // whole circle, and the hole comes out of that 75 long and 76 off its middle: seen from there
    // the circle's narrower than it's long, and where it starts and its middle are less than a
    // quarter turn apart. The end rises 1 in 1 along x, and first cuts the wall 3.4 above.
    let above = Part::block([-400.0, -200.0, -10.0], [600.0, 300.0, 250.0]);
    let leaning = Part::rod([20.0, -56.0, -85.0], [-180.0, -56.0, 115.0], 100.0);
    let leaning = leaning.less(&above.shape);
    let end = &leaning.description.faces[slope(&leaning) as usize - 1];
    assert!((end.area - PI * 100.0 * 100.0).abs() < 1e-3, "{}", end.area);
    for (what, plate, whole) in [
        ("square", square, 14.66),
        ("round", round, 14.66),
        ("a leaning bar", leaning, 71.6),
    ] {
        let base = plate.bored(AT, 3.4, -95.0, -9.0);
        let (to, end) = ends(&base);
        assert!(near(to, whole), "{what}: {to:?} {end:?}");
        let into = slope(&base);
        assert_eq!(end, HoleEnd::Open { at: to, into }, "{what}");
        // Clamped, a nut has nothing flat to sit on.
        let (lid, its) = (lid(), lengths(&base)[0]);
        let listed = [wall(0, lid.round(AT, 4.5)), its].map(|wall| Entry::Walls(vec![wall]));
        let found = read_across(&[&lid, &base], &listed, 6.0, 12.0, Some(13.0));
        let sloped = Fault::NotFlat {
            wall: its,
            side: Side::Nut,
            face: into,
        };
        assert_eq!(found.unwrap_err().faults, [sloped], "{what}");
    }
}

#[test]
fn a_ball_a_hole_is_drilled_into_isnt_in_its_way() {
    // A ball 20 across, drilled 6.8 across from its top to its middle and 4 across from there
    // on: its one face goes on down past the wall, outside the hole, and comes as near the axis
    // as the narrower hole's mouth. What ends the wall is the step between them.
    let body = make(&Primitive::Sphere { radius: 10.0 }).unwrap();
    let body = Part::of(translate(&body, [20.0, 20.0, -30.0]).unwrap());
    let part = body
        .bored(AT, 3.4, -30.0, -10.0)
        .bored(AT, 2.0, -50.0, -30.0);
    let (its, step) = (part.round(AT, 3.4), part.flat(2, -30.0));
    let mut own = vec![its, step];
    own.sort_unstable();
    assert_eq!(hole(&[&part], 0, its).own, own);
}

#[test]
fn which_length_of_a_tapped_wall_holds_a_screw_turns_on_no_order() {
    // Two lengths with a port between them, 20 and 7 long, under a lid drilled from either side:
    // the nearer one, however they're listed.
    let port = rod([-1.0, 20.0, -35.0], [61.0, 20.0, -35.0], 5.0);
    let ported = blind(40.0, 32.0).less(&port);
    let two = lengths(&ported);
    let swapped = [two[1], two[0]];
    let block = Part::block([0.0, 0.0, -10.0], [60.0, 40.0, 10.0]);
    let from_over = block.less(&rod([20.0, 20.0, 1.0], [20.0, 20.0, -11.0], 4.5));
    for lid in [lid(), from_over] {
        let over = Entry::Walls(vec![wall(0, lid.round(AT, 4.5))]);
        for listed in [two.clone(), swapped.to_vec()] {
            let entries = [over.clone(), Entry::Feature(listed.clone())];
            let stacks = read_listed(&[&lid, &ported], &entries, 8.0, true).unwrap();
            assert_eq!(tapped(&stacks[0]).hole.wall, two[0]);
            let entries = [over.clone(), Entry::Walls(listed)];
            let found = read_listed(&[&lid, &ported], &entries, 8.0, true).unwrap_err();
            assert_eq!(found.faults, [Fault::Farther([two[0], two[1]])]);
        }
    }
    // A body with ears from 50 to 60 down and from none to 10, tapped right through both, and
    // a plate between them, on the lower or filling the gap: which ear holds a screw isn't said.
    let ears = Part::block([0.0, 0.0, -60.0], [60.0, 40.0, 60.0])
        .less(&Part::block([-1.0, -1.0, -50.0], [51.0, 42.0, 40.0]).shape)
        .bored(AT, 3.4, -61.0, 1.0);
    let two = lengths(&ears);
    let mut both = [two[0], two[1]];
    both.sort_unstable();
    for plate in [bar(-50.0, -40.0, 4.5), bar(-50.0, -10.0, 4.5)] {
        let over = Entry::Walls(vec![wall(0, plate.round(AT, 4.5))]);
        for listed in [[two[0], two[1]], [two[1], two[0]]] {
            for its in [
                Entry::Feature(listed.to_vec()),
                Entry::Walls(listed.to_vec()),
            ] {
                let entries = [over.clone(), its];
                let found = read_listed(&[&plate, &ears], &entries, 8.0, true).unwrap_err();
                assert_eq!(found.faults, [Fault::Shared(both)]);
            }
        }
    }
}

/// How far up a face of `part` is, by its middle, in nanometres.
fn nm_up(part: &Part, face: u32) -> i64 {
    mm(part.description.faces[face as usize - 1].centroid[2]).nm()
}

/// A lid 10 thick, its top at z = 0, ⌀9 at [`AT`]: its plate starts 10 down.
fn lid() -> Part {
    bar(-10.0, 0.0, 4.5)
}

/// A block `thick` under [`lid`], tapped 6.8 across, `deep` to a flat bottom.
fn blind(thick: f64, deep: f64) -> Part {
    let block = Part::block([0.0, 0.0, -10.0 - thick], [60.0, 40.0, thick]);
    block.bored(AT, 3.4, -10.0 - deep, -9.0)
}

/// Every wall 6.8 across at [`AT`] in the second of two bodies, the nearest the lid first.
fn lengths(base: &Part) -> Vec<Wall> {
    let walls = base.rounds_down(AT, 3.4).into_iter();
    walls.map(|face| wall(1, face)).collect()
}

/// How far the thread of the hole tapped in `base` under [`lid`] is whole, and how the hole ends,
/// by the highest length of its wall.
fn ends(base: &Part) -> (Length, HoleEnd) {
    let lid = lid();
    let walls = [wall(0, lid.round(AT, 4.5)), lengths(base)[0]];
    let stacks = read(&[&lid, base], &walls.map(|wall| vec![wall]), 8.0, true).unwrap();
    let (parts, foot) = ([&lid, base], tapped(&stacks[0]));
    (whole_to(&parts, foot).0, end_of(&parts, foot))
}

fn is_closed_at(end: HoleEnd, want: f64) -> bool {
    matches!(end, HoleEnd::Closed { at } if near(at, want))
}

#[test]
fn a_tapped_hole_ends_where_a_port_or_a_gap_parts_it() {
    let lid = lid();
    let over = Entry::Walls(vec![wall(0, lid.round(AT, 4.5))]);
    let read =
        |base: &Part, listed: Entry| read_listed(&[&lid, base], &[over.clone(), listed], 8.0, true);
    let goes = |base: &Part, listed: Entry| {
        let stack = read(base, listed).unwrap().remove(0);
        let parts = [&lid, base];
        let (to, _) = whole_to(&parts, tapped(&stack));
        let end = end_of(&parts, tapped(&stack));
        (stack, to, end)
    };
    // 32 deep in 40, a port 10 across through it 25 down, so its wall is in two lengths, and it
    // opens into the port 20 down.
    let port = rod([-1.0, 20.0, -35.0], [61.0, 20.0, -35.0], 5.0);
    let ported = blind(40.0, 32.0).less(&port);
    let across = ported.face(|face| {
        matches!(face.surface, Surface::Cylinder { radius, .. } if (radius - 5.0).abs() < 1e-9)
    });
    let two = lengths(&ported);
    let [upper, lower] = two[..] else {
        panic!("{two:?}")
    };
    for listed in [Entry::Feature(two.clone()), Entry::Walls(vec![upper])] {
        let (stack, to, end) = goes(&ported, listed);
        assert_eq!(tapped(&stack).hole.wall, upper);
        assert!(near(to, 20.0), "{to:?}");
        assert_eq!(tapped(&stack).to, None);
        let into = across;
        assert_eq!(end, HoleEnd::Open { at: to, into });
        // An M8 × 40 with no washer has the 20 in.
        let engaged = stack.engaged(to, mm(40.0), mm(40.0), mm(0.0)).unwrap();
        assert!(near(engaged, 20.0), "{engaged:?}");
    }
    let found = read(&ported, Entry::Walls(vec![lower])).unwrap_err().faults;
    let uneven = Fault::NotFlat {
        wall: lower,
        side: Side::Head,
        face: across,
    };
    assert_eq!(found, [uneven]);
    // In whichever order they're listed, it's the farther that's named so.
    for listed in [[upper, lower], [lower, upper]] {
        let found = read(&ported, Entry::Walls(listed.to_vec())).unwrap_err();
        assert_eq!(found.faults, [Fault::Farther([upper, lower])]);
        assert_eq!(found.stacks, [None]);
    }

    // A ledge in the upper one, a half-moon from 14 to 16 down, keeps a screw out.
    let ledge = Part::block([10.0, 10.0, -26.0], [8.0, 20.0, 2.0]);
    let ledged = ported.and(&ledge.shape);
    let two = lengths(&ledged);
    for listed in [Entry::Feature(two.clone()), Entry::Walls(vec![two[0]])] {
        let closed = Fault::Closed {
            wall: two[0],
            side: Side::Head,
            face: ledged.flat(2, -26.0),
        };
        assert_eq!(read(&ledged, listed).unwrap_err().faults, [closed]);
    }

    // Two ports, 10 and 25 down: three lengths, and it opens into the first port, 5 down.
    let across = |z: f64| rod([-1.0, 20.0, z], [61.0, 20.0, z], 5.0);
    let twice = blind(40.0, 32.0).less(&across(-20.0)).less(&across(-35.0));
    let three = lengths(&twice);
    assert_eq!(three.len(), 3);
    for listed in [Entry::Feature(three.clone()), Entry::Walls(vec![three[0]])] {
        let (_, to, end) = goes(&twice, listed);
        assert!(near(to, 5.0), "{to:?}");
        assert!(matches!(end, HoleEnd::Open { at, .. } if at == to));
    }
    let found = read(&twice, Entry::Walls(vec![three[0], three[2]])).unwrap_err();
    assert_eq!(found.faults, [Fault::Farther([three[0], three[2]])]);

    // A pillar 40 long tapped 16 deep from each end: the lid's screw is in the nearer hole,
    // which is closed.
    let pillar = Part::block([0.0, 0.0, -50.0], [60.0, 40.0, 40.0])
        .bored(AT, 3.4, -26.0, -9.0)
        .bored(AT, 3.4, -51.0, -34.0);
    let both = lengths(&pillar);
    for listed in [Entry::Walls(vec![both[0]]), Entry::Feature(both.clone())] {
        let (stack, to, end) = goes(&pillar, listed);
        assert_eq!((tapped(&stack).hole.wall, to), (both[0], mm(16.0)));
        assert_eq!(end, HoleEnd::Closed { at: mm(16.0) });
    }
    let found = read(&pillar, Entry::Walls(both.clone())).unwrap_err();
    assert_eq!(found.faults, [Fault::Farther([both[0], both[1]])]);

    // A channel's ears, 6 thick and 30 apart, tapped through both; the second 20 thick, its
    // hole 15 deep; that one's hole drilled from below, stopping 5 short of the gap; and a leg
    // between the ears, not drilled. The first opens into the gap 6 down, whatever is past that.
    let ears = |second: f64| {
        let whole = Part::block([0.0, 0.0, -46.0 - second], [60.0, 40.0, 36.0 + second]);
        whole.less(&Part::block([-1.0, -1.0, -46.0], [51.0, 42.0, 30.0]).shape)
    };
    let through = ears(6.0).bored(AT, 3.4, -53.0, -9.0);
    let stopped = ears(20.0).bored(AT, 3.4, -61.0, -9.0);
    let from_below = ears(20.0)
        .bored(AT, 3.4, -20.0, -9.0)
        .bored(AT, 3.4, -67.0, -51.0);
    let between = through.and(&Part::block([0.0, 0.0, -34.0], [51.0, 40.0, 6.0]).shape);
    for base in [&through, &stopped, &from_below, &between] {
        let both = lengths(base);
        assert_eq!(both.len(), 2);
        for listed in [Entry::Walls(vec![both[0]]), Entry::Feature(both.clone())] {
            let (stack, to, end) = goes(base, listed);
            assert_eq!((tapped(&stack).to, to), (Some(mm(6.0)), mm(6.0)));
            let into = base.flat(2, -16.0);
            assert_eq!(end, HoleEnd::Open { at: to, into });
        }
        let found = read(base, Entry::Walls(both.clone())).unwrap_err();
        assert_eq!(found.faults, [Fault::Farther([both[0], both[1]])]);
        // The far ear alone is 36 off the lid.
        let found = read(base, Entry::Walls(vec![both[1]])).unwrap_err();
        assert!(!found.faults.is_empty());
    }

    // A clamped plate in two layers is refused as ever.
    let clamped = ears(6.0).bored(AT, 4.5, -53.0, -9.0);
    let walls: Vec<Wall> = clamped
        .rounds(AT, 4.5)
        .iter()
        .map(|&face| wall(1, face))
        .collect();
    let listed = [over.clone(), Entry::Feature(walls.clone())];
    let found = read_listed(&[&lid, &clamped], &listed, 8.0, false)
        .unwrap_err()
        .faults;
    assert_eq!(found, [Fault::Split(walls)]);
}

#[test]
fn the_two_strips_of_a_wall_that_a_port_leaves_level_are_lengths_of_one_tapped_hole() {
    // 30 deep in 40, relieved from 10 to 17.8 down and from 20 to 24, so its wall is 10 long,
    // then 2.2, then 6. A port 4.06 across goes level through the middle of the 2.2, 0.9 to one
    // side of the hole's axis. At that length's ends it's half √(2.03² − 1.1²) = 1.706 wide, so
    // everywhere there it takes from 0.8 one side of the axis to 2.6 the other, at least, and
    // never to 3.4: a strip is left on each side, both from 17.8 to 20 down.
    let lid = lid();
    let port = rod([-1.0, 20.9, -28.9], [61.0, 20.9, -28.9], 2.03);
    let base = blind(40.0, 30.0)
        .bored(AT, 7.0, -27.8, -20.0)
        .bored(AT, 5.5, -34.0, -30.0)
        .less(&port);
    let four = lengths(&base);
    let [upper, one, other, lower] = four[..] else {
        panic!("{four:?}")
    };
    let middles = [one, other].map(|its| base.description.faces[its.face as usize - 1].centroid);
    assert!(middles.iter().all(|at| (at[2] + 28.9).abs() < 1e-3));
    assert!((middles[0][1] - 20.9) * (middles[1][1] - 20.9) < 0.0);
    let over = Entry::Walls(vec![wall(0, lid.round(AT, 4.5))]);
    let read = |listed: Entry| read_listed(&[&lid, &base], &[over.clone(), listed], 8.0, true);
    for listed in [
        Entry::Feature(vec![upper, one, other, lower]),
        Entry::Feature(vec![lower, other, one, upper]),
        Entry::Feature(vec![one, upper]),
        Entry::Feature(vec![other, upper]),
        Entry::Walls(vec![upper]),
    ] {
        let stack = read(listed).unwrap().remove(0);
        let foot = tapped(&stack);
        assert_eq!((foot.hole.wall, foot.from), (upper, mm(0.0)));
        // Into the relief, by its flat end.
        let open = HoleEnd::Open {
            at: mm(10.0),
            into: base.flat(2, -20.0),
        };
        assert_eq!(foot.end(&[]), Some(open));
        assert_eq!(foot.whole_to(&[]), Some((mm(10.0), None)));
    }
    // Each is another length of the hole, so one listed twice, and each is the other's.
    for (listed, first) in [
        ([upper, one], upper),
        ([other, upper], upper),
        ([one, lower], one),
        ([lower, other], other),
    ] {
        let found = read(Entry::Walls(listed.to_vec())).unwrap_err().faults;
        let farther = listed.into_iter().find(|&its| its != first).unwrap();
        assert_eq!(found, [Fault::Farther([first, farther])]);
    }
    // Of two as high, the first by number.
    let mut strips = [one, other];
    strips.sort_by_key(|its| its.face);
    for listed in [[one, other], [other, one]] {
        let found = read(Entry::Walls(listed.to_vec())).unwrap_err().faults;
        assert_eq!(found, [Fault::Farther(strips)]);
    }
}

#[test]
fn a_tapped_wall_with_a_groove_round_it_reads_the_same_whichever_length_is_listed() {
    // Half round, 4 long, its middle 7 down one 32 deep: its wall is from 0 to 5, and from 9 to
    // the bottom. And square, from 8 to 11 down one 25 deep. It opens into the groove.
    let lid = lid();
    let groove = make(&Primitive::Torus {
        major_radius: 3.4,
        minor_radius: 2.0,
    });
    let groove = translate(&groove.unwrap(), [20.0, 20.0, -17.0]).unwrap();
    let round = blind(40.0, 32.0).less(&groove.shape);
    let square = blind(40.0, 25.0).bored(AT, 4.5, -21.0, -18.0);
    let over = Entry::Walls(vec![wall(0, lid.round(AT, 4.5))]);
    for (base, at, is_round) in [(&round, 5.0, true), (&square, 8.0, false)] {
        let two = lengths(base);
        let [upper, lower] = two[..] else {
            panic!("{two:?}")
        };
        for listed in [
            Entry::Feature(vec![upper, lower]),
            Entry::Feature(vec![lower, upper]),
            Entry::Walls(vec![upper]),
            Entry::Walls(vec![lower]),
        ] {
            let entries = [over.clone(), listed];
            let stack = read_listed(&[&lid, base], &entries, 8.0, true)
                .unwrap()
                .remove(0);
            let foot = tapped(&stack);
            assert_eq!((foot.from, foot.to), (mm(0.0), Some(mm(at))));
            assert_eq!(foot.hole.wall, upper);
            assert_eq!((&foot.parts, &foot.cuts), (&vec![], &vec![]));
            let Some(HoleEnd::Open { at: ends, into }) = foot.end(&[]) else {
                panic!("{foot:?}")
            };
            assert_eq!(ends, mm(at));
            let surface = &base.description.faces[into as usize - 1].surface;
            assert_eq!(matches!(surface, Surface::Torus { .. }), is_round);
            assert!(is_round || into == square.flat(2, -18.0), "into {into}");
        }
    }
    // Two of them, its wall in three lengths: whichever is listed, it's the first its thread
    // starts in, whole for 8.
    let twice = blind(40.0, 32.0)
        .bored(AT, 4.5, -21.0, -18.0)
        .bored(AT, 4.5, -31.0, -28.0);
    let three = lengths(&twice);
    assert_eq!(three.len(), 3);
    for listed in &three {
        let entries = [over.clone(), Entry::Walls(vec![*listed])];
        let stacks = read_listed(&[&lid, &twice], &entries, 8.0, true).unwrap();
        let foot = tapped(&stacks[0]);
        assert_eq!((foot.from, foot.to), (mm(0.0), Some(mm(8.0))));
        assert_eq!(foot.hole.wall, three[0]);
    }

    // The square one fed by a port 3 across from the side, about where it starts, in it, and
    // about where it ends: its thread is whole to the port or to it, and opens there.
    for (port, whole, to) in [
        (8.0, 6.5, None),
        (9.0, 7.5, None),
        (10.0, 8.0, Some(8.0)),
        (11.0, 8.0, Some(8.0)),
    ] {
        let level = -10.0 - port;
        let fed = square.less(&rod([20.0, 20.0, level], [61.0, 20.0, level], 1.5));
        let two = lengths(&fed);
        assert_eq!(two.len(), 2);
        for listed in [Entry::Walls(vec![two[0]]), Entry::Feature(two.clone())] {
            let entries = [over.clone(), listed];
            let parts = [&lid, &fed];
            let stacks = read_listed(&parts, &entries, 8.0, true).unwrap();
            let foot = tapped(&stacks[0]);
            assert_eq!(foot.to, to.map(mm), "{port}");
            let (is_whole, _) = whole_to(&parts, foot);
            assert!(near(is_whole, whole), "{port}: {is_whole:?}");
            let end = end_of(&parts, foot);
            assert!(
                matches!(end, HoleEnd::Open { at, .. } if at == is_whole),
                "{port}: {end:?}"
            );
        }
    }
}

#[test]
fn a_hole_is_closed_by_what_narrows_it_though_its_edge_there_is_broken() {
    let lid = lid();
    // A wall cut at its seam is in pieces, any of which is the wall's name.
    let screw = |base: &Part, diameter: f64, is_tapped: bool| {
        let base_wall = wall(1, base.rounds(AT, 3.4)[0]);
        let walls = [vec![wall(0, lid.round(AT, 4.5))], vec![base_wall]];
        read(&[&lid, base], &walls, diameter, is_tapped)
    };
    let foot = |base: &Part| {
        let stack = screw(base, 8.0, true).unwrap().remove(0);
        let (parts, foot) = ([&lid, base], tapped(&stack));
        (whole_to(&parts, foot).0, foot.to, end_of(&parts, foot))
    };
    // An oil hole 3 across at the bottom of one 16 deep: to a flat, to a drill's point, to a
    // ball's end, and to a corner rounded by 1.
    let oil = rod([-1.0, 20.0, -26.0], [61.0, 20.0, -26.0], 1.5);
    let flat = || blind(30.0, 16.0);
    let pointed = flat().less(&cone(AT, (-28.0, 0.0), (-26.0, 3.4)));
    let round = flat().less(&ball([20.0, 20.0, -26.0], 3.4));
    let rounded = eased(&blind(30.0, 17.0), 3.4, -27.0, 1.0);
    for (what, base) in [
        ("flat", flat()),
        ("pointed", pointed),
        ("round-ended", round),
        ("rounded", rounded),
    ] {
        let (to, whole, end) = foot(&base.less(&oil));
        assert!(near(to, 14.5), "{what}: {to:?}");
        assert_eq!(whole, None, "{what}");
        assert!(is_closed_at(end, 16.0), "{what}: {end:?}");
    }
    // And two that cross there leave four arcs of its bottom's edge, each of 37.6°.
    let other = rod([20.0, -1.0, -26.0], [20.0, 41.0, -26.0], 1.5);
    let (to, _, end) = foot(&flat().less(&oil).less(&other));
    assert!(near(to, 14.5) && is_closed_at(end, 16.0), "{to:?} {end:?}");
    // The same with its middle over the bottom, so that its edge in the wall comes back in
    // under its widest: from each side, and right through.
    let ways = [
        ([20.0, 20.0], [61.0, 20.0]),
        ([20.0, 20.0], [-1.0, 20.0]),
        ([20.0, 20.0], [20.0, 41.0]),
        ([20.0, 20.0], [20.0, -1.0]),
        ([-1.0, 20.0], [61.0, 20.0]),
        ([20.0, -1.0], [20.0, 41.0]),
    ];
    for over in [0.0, 0.4, 0.75, 0.9, 1.2, 1.43] {
        for ([a, b], [c, d]) in ways {
            let level = -26.0 + over;
            let oil = rod([a, b, level], [c, d, level], 1.5);
            for base in [flat(), flat().less(&cone(AT, (-28.0, 0.0), (-26.0, 3.4)))] {
                let (to, whole, end) = foot(&base.less(&oil));
                let what = format!("{over} over, to ({c}, {d})");
                assert!(near(to, 14.5 - over), "{what}: {to:?}");
                assert_eq!(whole, None, "{what}");
                assert!(is_closed_at(end, 16.0), "{what}: {end:?}");
            }
        }
    }
    // A ledge 2 high over half the flat bottom: a screw stops on that, 14 down.
    let ledge = Part::block([10.0, 10.0, -26.0], [10.0, 20.0, 2.0]);
    let (to, whole, end) = foot(&flat().and(&ledge.shape));
    assert_eq!((to, whole), (mm(14.0), None));
    assert!(is_closed_at(end, 14.0), "{end:?}");

    // A flat bottom 30° off square, 16 down at its nearest, on the side of the least x: level
    // with the axis it's 3.4 tan 30° lower.
    let lean = 3f64.sqrt() / 3.0;
    let low = |x: f64| -26.0 - (x - 16.6) * lean;
    let tilted = {
        let drill = Part::rod([20.0, 20.0, -9.0], [20.0, 20.0, -35.0], 3.4);
        let under = across(&[
            [0.0, -60.0],
            [40.0, -60.0],
            [40.0, low(40.0)],
            [0.0, low(0.0)],
        ]);
        let block = Part::block([0.0, 0.0, -50.0], [60.0, 40.0, 40.0]);
        block.less(&drill.less(&under.shape).shape)
    };
    let (to, whole, end) = foot(&tilted);
    assert_eq!(whole, None);
    assert!(near(to, 16.0) && is_closed_at(end, 16.0), "{to:?} {end:?}");
    // With a slot through it that takes all of its bottom nearer than x = 19, the nearest place
    // left is there: 16 + 2.4 tan 30°. The thread is whole to the slot's top, 14 down.
    let slotted = tilted.less(&Part::block([5.0, -1.0, -40.0], [14.0, 42.0, 16.0]).shape);
    let (to, _, end) = foot(&slotted);
    assert_eq!(to, mm(14.0));
    assert!(is_closed_at(end, 17.385_641), "{end:?}");

    // One that widens first isn't closed by what narrows farther on: in a ball about it, 10
    // across and 4 above its flat bottom; in one 10 across with no more of a bottom, a slot 2
    // wide through its rim or not; or in a cone from 8 down with a floor that leans.
    let chamber = flat().less(&ball([20.0, 20.0, -22.0], 5.0));
    let hollow = blind(30.0, 12.0).less(&ball([20.0, 20.0, -24.0], 5.0));
    let under = across(&[[0.0, -60.0], [40.0, -60.0], [40.0, -25.0], [0.0, -17.0]]);
    let flare = Part::of(translate(&cone(AT, (-24.0, 6.0), (-18.0, 3.4)), [0.0; 3]).unwrap());
    let flared = blind(30.0, 8.0).less(&flare.less(&under.shape).shape);
    let above = 5f64.mul_add(5.0, -3.4 * 3.4).sqrt();
    for (what, base, at, is_ball) in [
        ("a chamber", &chamber, 12.0 - above, true),
        ("a hollow", &hollow, 14.0 - above, true),
        ("a flare", &flared, 8.0, false),
    ] {
        let (to, whole, end) = foot(base);
        assert_eq!((to, whole), (mm(at), Some(mm(at))), "{what}");
        let HoleEnd::Open { at: ends, into } = end else {
            panic!("{what}: {end:?}")
        };
        assert_eq!(ends, mm(at), "{what}");
        // OCCT leaves a ball in two halves.
        let is_it = match base.description.faces[into as usize - 1].surface {
            Surface::Sphere { .. } => is_ball,
            Surface::Cone { .. } => !is_ball,
            _ => false,
        };
        assert!(is_it, "{what}: into {into}");
    }
    let slot = Part::block([20.0, 19.0, -21.5], [41.0, 2.0, 2.0]);
    let (to, whole, end) = foot(&hollow.less(&slot.shape));
    assert_eq!((to, whole), (mm(9.5), None));
    assert!(
        matches!(end, HoleEnd::Open { at, .. } if at == to),
        "{end:?}"
    );

    // Tapped right through a block with a slot undercut in it from below, 8 off the slot's
    // middle; and one undercut from its side: the wall starts again on the lip under the
    // cavity, and the lip, whose top faces up the hole, is no end of it.
    let slot = Part::block([-1.0, 7.0, -51.0], [62.0, 10.0, 10.0]);
    let slot = slot.and(&Part::block([-1.0, 3.0, -42.0], [62.0, 18.0, 8.0]).shape);
    let undercut = Part::block([20.0, -1.0, -24.0], [41.0, 42.0, 6.0]);
    let undercut = undercut.and(&Part::block([22.0, -1.0, -31.0], [39.0, 42.0, 9.0]).shape);
    for (thick, cut, at) in [(40.0, slot, 24.0), (20.0, undercut, 8.0)] {
        let (to, whole, end) = foot(&blind(thick, thick + 1.0).less(&cut.shape));
        assert_eq!((to, whole), (mm(at), None));
        assert!(
            matches!(end, HoleEnd::Open { at, .. } if at == to),
            "{end:?}"
        );
    }

    // A clamped hole that ends so is closed, whether or not something's cut across it there;
    // and a slope it comes out through isn't an end.
    let under = |base: &Part| screw(base, 6.0, false).unwrap_err().faults;
    let base = flat().less(&oil);
    let bottoms = base.flats(2, -26.0);
    let closed = Fault::Closed {
        wall: wall(1, base.rounds(AT, 3.4)[0]),
        side: Side::Nut,
        face: bottoms[0],
    };
    assert_eq!(under(&base), [closed]);
    let out = across(&[
        [0.0, low(0.0)],
        [40.0, low(40.0)],
        [40.0, -10.0],
        [0.0, -10.0],
    ]);
    let out = out.bored(AT, 3.4, -60.0, -9.0);
    let slope = Fault::NotFlat {
        wall: wall(1, out.round(AT, 3.4)),
        side: Side::Nut,
        face: slope(&out),
    };
    assert_eq!(under(&out), [slope]);
}

#[test]
fn a_length_a_port_leaves_beside_another_is_the_same_hole() {
    // Tapped 16 deep to a flat bottom, a port 5.2 across drilled right through it 14 down and 1
    // aside. It's past the wall's far side, 3.4 off, by √(2.6² − 2.4²) = 1 either way of its
    // middle, so what's left of the wall under it there, 1 high, is a length of its own, and
    // the rest of the wall goes down to the same bottom beside it.
    let lid = lid();
    let base = blind(30.0, 16.0).less(&rod([-1.0, 21.0, -24.0], [61.0, 21.0, -24.0], 2.6));
    let two = lengths(&base);
    let [upper, lower] = two[..] else {
        panic!("{two:?}")
    };
    let read = |listed: Entry| {
        let over = Entry::Walls(vec![wall(0, lid.round(AT, 4.5))]);
        read_listed(&[&lid, &base], &[over, listed], 8.0, true)
    };
    for listed in [
        Entry::Feature(vec![upper, lower]),
        Entry::Feature(vec![lower, upper]),
        Entry::Walls(vec![upper]),
    ] {
        let stack = read(listed).unwrap().remove(0);
        let (parts, foot) = ([&lid, &base], tapped(&stack));
        assert_eq!((foot.hole.wall, foot.to), (upper, None));
        let (to, _) = whole_to(&parts, foot);
        assert!(near(to, 11.4), "{to:?}");
        let end = end_of(&parts, foot);
        assert!(is_closed_at(end, 16.0), "{end:?}");
    }
    let found = read(Entry::Walls(vec![lower, upper])).unwrap_err().faults;
    assert_eq!(found, [Fault::Farther([upper, lower])]);
    let found = read(Entry::Walls(vec![lower])).unwrap_err().faults;
    assert!(
        matches!(found[..], [Fault::NotFlat { wall, side: Side::Head, .. }] if wall == lower),
        "{found:?}"
    );
}

#[test]
fn a_face_closes_a_clamped_hole_where_it_comes_nearer_than_the_wall_and_nowhere_else() {
    // 6.8 across to 10 down, then relieved 14 across to 16, where it narrows by 45° to 2 across.
    // A port from the axis out leaves half of that. The slope a plate ends in, falling 1 in 5,
    // cuts all round it: through 18.94 down on the axis, it leaves the cone (33 − 28.94) / 1.2 =
    // 3.383 off at its nearest, and through 18.9, 3.417. A port 10.52 across right through takes
    // all that's nearer than 3.407. Past those the hole opens in the slope, or the port.
    let lid = lid();
    let over = wall(0, lid.round(AT, 4.5));
    let bored = |base: &Part| base.bored(AT, 3.4, -21.0, -9.0);
    let relieve = |base: &Part| {
        let relieved = bored(base).bored(AT, 7.0, -26.0, -20.0);
        relieved.less(&cone(AT, (-32.0, 1.0), (-26.0, 7.0)))
    };
    let whole = || Part::block([0.0, 0.0, -60.0], [60.0, 40.0, 50.0]);
    let port =
        |from: f64, level: f64, radius: f64| rod([from, 20.0, level], [61.0, 20.0, level], radius);
    let leaning = |level: f64| {
        relieve(&across(&[
            [0.0, level - 4.0],
            [60.0, level + 8.0],
            [60.0, -10.0],
            [0.0, -10.0],
        ]))
    };
    // Relieved to 20 down, with half a ball 14 across under that. A port 12 across, 24 down,
    // leaves of the ball what's 5.988 off and farther: 3.625 under its middle, √(7² − 3.625²).
    let ended = bored(&whole())
        .bored(AT, 7.0, -30.0, -20.0)
        .less(&ball([20.0, 20.0, -30.0], 7.0));
    // One 8 across, 26 down, takes the ball's foot: what's left is √(4² − 0.25²) = 3.992 off and
    // farther, since the two cross 5.75 under the ball's middle at x = 20.
    let footless = ended.less(&port(-1.0, -36.0, 4.0));
    // Straight, with a groove round it 1.5 deep, which only widens it. A port 4 across from the
    // axis out takes the seam of the groove's face, so nothing says which side of its ring that is.
    let line = |start: [f64; 2], end: [f64; 2]| Curve::Line { start, end };
    let half_round = Curve::Arc {
        center: [3.4, -35.0],
        start: [3.4, -36.5],
        end: [3.4, -33.5],
        radius: 1.5,
        start_angle: -0.5 * PI,
        end_angle: 0.5 * PI,
    };
    let groove = turned(vec![
        line([0.0, -36.5], [3.4, -36.5]),
        half_round,
        line([3.4, -33.5], [0.0, -33.5]),
        line([0.0, -33.5], [0.0, -36.5]),
    ]);
    let grooved = whole().bored(AT, 3.4, -61.0, -9.0).less(&groove);
    let drilled = relieve(&whole());
    let half = drilled.less(&port(20.0, -33.6, 5.26));
    let ported = drilled.less(&port(-1.0, -33.6, 5.26));
    let ended = ended.less(&port(-1.0, -34.0, 6.0));
    let grooved = grooved.less(&port(20.0, -35.0, 2.0));
    let (left, taken) = (leaning(-28.94), leaning(-28.9));
    let is_cone = |face: &FaceDescription| matches!(face.surface, Surface::Cone { .. });
    let port_of = |part: &Part, its: f64| {
        part.face(|face| {
            matches!(&face.surface, Surface::Cylinder { radius, .. }
                if (radius - its).abs() < 1e-9)
        })
    };
    for (what, base, is_closed, face) in [
        ("half a cone", &half, true, half.face(is_cone)),
        ("a slope leaves", &left, true, left.face(is_cone)),
        ("a slope takes", &taken, false, slope(&taken)),
        ("a port takes", &ported, false, port_of(&ported, 5.26)),
        ("a ball's end", &ended, false, port_of(&ended, 6.0)),
        ("a ball's foot", &footless, false, port_of(&footless, 4.0)),
        ("a groove", &grooved, false, port_of(&grooved, 2.0)),
    ] {
        // The nearest the lid, of the two the groove leaves.
        let (wall, side) = (lengths(base)[0], Side::Nut);
        let fault = if is_closed {
            Fault::Closed { wall, side, face }
        } else {
            Fault::NotFlat { wall, side, face }
        };
        let listed = [over, wall].map(|wall| Entry::Walls(vec![wall]));
        // The nut would sit in the relief, if it went in.
        let found = read_across(&[&lid, base], &listed, 6.0, 12.0, Some(13.0));
        assert_eq!(found.unwrap_err().faults, [fault], "{what}");
    }
}

#[test]
fn a_cone_that_a_port_parts_is_as_near_a_holes_axis_as_its_narrow_end() {
    // 6.8 across to 10 down, then relieved 14 across to 16, where it narrows to 9 by 19.5, and 12
    // across from there. A port 9 across goes through that cone, 18 down and 1 aside. It's 4.243
    // wide either way at the cone's narrow end, so it takes that from 3.243 one side of the axis
    // to past the other, and 4.031 at its wide end, so some of that's left past 5.031. So a part
    // of the cone is cut off from its narrow end, and comes no nearer than about 5.5: neither
    // part is in a screw's way, and a nut as wide as the narrow end goes in to the relief's floor.
    let lid = lid();
    let base = Part::block([0.0, 0.0, -60.0], [60.0, 40.0, 50.0])
        .bored(AT, 3.4, -21.0, -9.0)
        .bored(AT, 7.0, -26.0, -20.0)
        .less(&cone(AT, (-29.5, 4.5), (-26.0, 7.0)))
        .bored(AT, 6.0, -61.0, -29.5)
        .less(&rod([-1.0, 21.0, -28.0], [61.0, 21.0, -28.0], 4.5));
    let faces = &base.description.faces;
    let cones = faces
        .iter()
        .filter(|face| matches!(face.surface, Surface::Cone { .. }));
    assert_eq!(cones.count(), 2);
    let its = wall(1, base.round(AT, 3.4));
    let listed = [wall(0, lid.round(AT, 4.5)), its].map(|wall| Entry::Walls(vec![wall]));
    let read = |across: f64| read_across(&[&lid, &base], &listed, 6.0, 12.0, Some(across));
    let stacks = read(9.0).unwrap();
    let Foot::Nut(nut) = &stacks[0].foot else {
        panic!("{:?}", stacks[0].foot)
    };
    assert_eq!((nut.face, nut.inner), (base.flat(2, -20.0), mm(6.8)));
    let found = read(9.2).unwrap_err().faults;
    let [
        Fault::TooWide {
            wall,
            side: Side::Nut,
            floor,
            reaches,
            ..
        },
    ] = found[..]
    else {
        panic!("{found:?}")
    };
    assert_eq!((wall, floor, reaches), (its, mm(9.0), Some(mm(4.6))));
}

#[test]
fn a_bead_round_a_relief_lets_in_what_its_throat_does() {
    // 6.8 across to 10 down, then relieved 14 across, and 20 under that a bead round it that
    // leaves 11: a nut as wide sits on the relief's floor, and one wider on the plate's far face.
    // The relief is turned from a sketch of its side, its bead an arc in that, so no edge of the
    // bead is round its throat, as one is of a ring of the kernel's own.
    let lid = lid();
    let line = |start: [f64; 2], end: [f64; 2]| Curve::Line { start, end };
    let bead = Curve::Arc {
        center: [7.0, -40.0],
        start: [7.0, -41.5],
        end: [7.0, -38.5],
        radius: 1.5,
        start_angle: 1.5 * PI,
        end_angle: 0.5 * PI,
    };
    let relief = turned(vec![
        line([0.0, -61.0], [7.0, -61.0]),
        line([7.0, -61.0], [7.0, -41.5]),
        bead,
        line([7.0, -38.5], [7.0, -20.0]),
        line([7.0, -20.0], [0.0, -20.0]),
        line([0.0, -20.0], [0.0, -61.0]),
    ]);
    let base = Part::block([0.0, 0.0, -60.0], [60.0, 40.0, 50.0])
        .bored(AT, 3.4, -21.0, -9.0)
        .less(&relief);
    let ring = base.face(|face| matches!(face.surface, Surface::Torus { .. }));
    let is_throat = |edge: &u32| {
        let curve = &base.description.edges[*edge as usize - 1].curve;
        matches!(curve, EdgeCurve::Circle { radius, .. } if (radius - 5.5).abs() < 1e-6)
    };
    let edges = &base.topology.face_edges[ring as usize - 1];
    assert!(!edges.iter().any(is_throat), "{edges:?}");
    let walls = [wall(0, lid.round(AT, 4.5)), wall(1, base.round(AT, 3.4))];
    let listed = walls.map(|wall| Entry::Walls(vec![wall]));
    let floor = base.flat(2, -20.0);
    let over = Over {
        face: floor,
        opening: mm(11.0),
        below: mm(40.0),
    };
    for (across, face, inner, over) in [
        (11.0, floor, 6.8, None),
        (11.2, base.flat(2, -60.0), 14.0, Some(over)),
    ] {
        let stacks = read_across(&[&lid, &base], &listed, 6.0, 12.0, Some(across)).unwrap();
        let Foot::Nut(nut) = &stacks[0].foot else {
            panic!("{:?}", stacks[0].foot)
        };
        assert_eq!((nut.face, nut.inner), (face, mm(inner)), "{across}");
        assert_eq!(nut.over, over, "{across}");
    }
}

#[test]
fn a_tapped_hole_opens_where_its_wall_is_first_taken() {
    // Each hole is 6.8 across and tapped 20 deep under the lid but where it's said, and `at` is
    // by hand from what takes its end alone: a level port's top, `radius` over its middle, since
    // each goes under the hole's axis or no more than 3.4 to one side of it. What's past there
    // is never looked for.
    let opens = |what: &str, base: &Part, want: f64, radius: Option<f64>| {
        let (to, end) = ends(base);
        let HoleEnd::Open { at, into } = end else {
            panic!("{what}: {end:?}")
        };
        assert!(near(at, want) && to == at, "{what}: {to:?}, {end:?}");
        let its = match base.description.faces[into as usize - 1].surface {
            Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => Some(radius),
            _ => None,
        };
        assert_eq!(its.map(mm), radius.map(mm), "{what}");
    };
    let port = |y: f64, z: f64, radius: f64| rod([-1.0, y, z], [61.0, y, z], radius);
    let over = |x: f64, z: f64, radius: f64| rod([x, -1.0, z], [x, 41.0, z], radius);
    let plain = blind(40.0, 20.0);
    let pointed = plain.less(&cone(AT, (-37.0, 0.0), (-30.0, 3.4)));
    let turned = rod([19.874, -1.0, -30.0], [20.126, 41.0, -30.0], 4.5);

    // Into a gallery 9 across at its end, from a flat or a drill's point, a 4 mm drill going on
    // or not. Two that take it together, 5.4 across 0.8 to one side and 5.3 across 1.4 to the
    // other. And a ball, its middle 19 down and 1 aside: √(4.8² − 2.4²) over that.
    let gallery = plain.less(&port(20.0, -30.0, 4.5));
    let two = plain.less(&port(20.8, -30.0, 2.7));
    let room = ball([20.0, 21.0, -29.0], 4.8);
    for (what, base, at, radius) in [
        ("along x", &gallery, 15.5, 4.5),
        ("along y", &plain.less(&over(20.0, -30.0, 4.5)), 15.5, 4.5),
        ("near y", &plain.less(&turned), 15.5, 4.5),
        ("aside", &plain.less(&port(20.5, -30.0, 4.5)), 15.5, 4.5),
        ("a point", &pointed.less(&port(20.0, -30.0, 4.5)), 15.5, 4.5),
        ("a pilot", &gallery.bored(AT, 2.0, -51.0, -29.0), 15.5, 4.5),
        ("two", &two.less(&port(18.6, -30.0, 2.65)), 17.3, 2.7),
        ("a ball", &plain.less(&room), 14.843_078, 4.8),
        ("a ball, a point", &pointed.less(&room), 14.843_078, 4.8),
    ] {
        opens(what, base, at, Some(radius));
    }

    // Over a gallery that ends in a drill's point of 118°, 4.5/tan 59° = 2.70387 long: far past
    // the hole, and 2 or 1.3 past its axis, so that the point takes a part of its end.
    let drilled = |to: f64| {
        let points = vec![
            [-1.0, 20.0, -30.0],
            [to + 2.703_87, 20.0, -30.0],
            [to, 20.0, -25.5],
            [-1.0, 20.0, -25.5],
        ];
        let along = Axis {
            origin: points[0],
            direction: [1.0, 0.0, 0.0],
        };
        revolve(&Profile { points }, &along, 360.0).unwrap().shape
    };
    for to in [47.0, 22.0, 21.3] {
        opens("drilled", &plain.less(&drilled(to)), 15.5, Some(4.5));
    }
    // And one that widens along its way, 9.2 across to 10.4, 1 aside of a drill's point: found
    // by its top at each of two million places round the hole.
    let points = vec![
        [-1.0, 21.0, -29.0],
        [61.0, 21.0, -29.0],
        [61.0, 21.0, -23.8],
        [-1.0, 21.0, -24.4],
    ];
    let along = Axis {
        origin: points[0],
        direction: [1.0, 0.0, 0.0],
    };
    let taper = revolve(&Profile { points }, &along, 360.0).unwrap().shape;
    opens("a taper", &pointed.less(&taper), 14.165_305, None);

    // Through one wall of a tube, 30 across inside with its axis 30 down, or both.
    let tube = |deep: f64| blind(60.0, deep).less(&port(20.0, -40.0, 15.0));
    opens("a tube", &tube(20.0), 15.0, Some(15.0));
    opens("a tube, through", &tube(61.0), 15.0, Some(15.0));

    // Through the side of a round body 60 across, the hole about its axis or 8 to one side.
    for x in [20.0, 28.0] {
        let body = Part::rod([x, 20.0, -60.0], [x, 20.0, -10.0], 30.0);
        let body = body.bored(AT, 3.4, -30.0, -9.0);
        let through = rod([-11.0, 20.0, -30.0], [59.0, 20.0, -30.0], 4.5);
        opens("a round body", &body.less(&through), 15.5, Some(4.5));
    }
    // A second gallery that comes in from one side and ends in the first: as wide, or 12 across,
    // whose top is 6 over its middle.
    let main = plain.less(&over(20.0, -30.0, 4.5));
    for (radius, at) in [(4.5, 15.5), (6.0, 14.0)] {
        let branch = rod([-1.0, 20.0, -30.0], [20.0, 20.0, -30.0], radius);
        opens("a branch", &main.less(&branch), at, Some(radius));
    }
    // A hole from below on the same line that ends in the gallery's foot, and a wider one that
    // starts and ends in it; and the gallery parted by a slot along its middle.
    let below = gallery.bored(AT, 3.4, -51.0, -33.5);
    opens("from below", &below, 15.5, Some(4.5));
    let inside = gallery.bored(AT, 4.2, -32.9, -30.5);
    opens("inside it", &inside, 15.5, Some(4.5));
    let slot = Part::block([-1.0, 14.5, -30.5], [62.0, 11.0, 1.0]);
    opens(
        "a slot along it",
        &gallery.less(&slot.shape),
        15.5,
        Some(4.5),
    );
    // One gallery over another, 18 and 22 down, and a third 26 down; beside another, 8 across
    // and 19.5 down; and over a ball.
    let first = plain.less(&port(20.0, -28.0, 4.5));
    let second = first.less(&over(20.0, -32.0, 4.5));
    let third = second.less(&port(20.0, -36.0, 4.5));
    let beside = plain.less(&port(19.0, -28.0, 4.5));
    for (what, base) in [
        ("one over another", &second),
        ("three", &third),
        ("beside", &beside.less(&port(20.0, -29.5, 4.0))),
        ("over a ball", &first.less(&ball([21.0, 20.0, -34.0], 6.0))),
    ] {
        opens(what, base, 13.5, Some(4.5));
    }

    // Right through the plate; and with a channel half round along the face it comes out in.
    let through = blind(20.0, 21.0);
    opens("through", &through, 20.0, None);
    let channel = through.less(&port(20.0, -30.0, 4.5));
    opens("a channel", &channel, 15.5, Some(4.5));
    // Through an ear 6 thick, over a leg whose top is a ridge 8 down that falls 45° either way.
    let ridge = across(&[
        [0.0, -60.0],
        [60.0, -60.0],
        [60.0, -10.0],
        [0.0, -10.0],
        [0.0, -16.0],
        [50.0, -16.0],
        [50.0, -48.0],
        [20.0, -18.0],
        [0.0, -38.0],
    ]);
    opens("a ridge", &ridge.bored(AT, 3.4, -17.0, -9.0), 6.0, None);
    // Through one 10 thick, a groove 2 across along its far edge at the hole's side, over a leg
    // whose top falls 1 in 5.
    let ears = across(&[
        [0.0, -60.0],
        [60.0, -60.0],
        [60.0, -10.0],
        [0.0, -10.0],
        [0.0, -20.0],
        [50.0, -20.0],
        [50.0, -24.0],
        [0.0, -34.0],
    ]);
    let grooved = ears
        .bored(AT, 3.4, -21.0, -9.0)
        .less(&over(23.4, -20.0, 1.0));
    opens("a groove", &grooved, 9.0, Some(1.0));
}

#[test]
fn a_neighbours_bottom_is_its_own_though_something_is_drilled_across_it() {
    // 15 along from a plate's own hole, another joint's tapped 12 deep to a flat bottom, an oil
    // hole 3 across through it there along y: that's an edge, 13.5 off, and the bottom, whose
    // near side is 11.6 off, isn't.
    let beside = [35.0, 20.0];
    let mid = bar(0.0, 20.0, 5.5).bored(beside, 3.4, 8.0, 21.0).less(&rod(
        [35.0, -1.0, 8.0],
        [35.0, 41.0, 8.0],
        1.5,
    ));
    let base = bar(-12.0, 0.0, 5.5);
    let parts = [&mid, &base];
    let stack = one(&[(&mid, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    let other = hole(&parts, 0, mid.round(beside, 3.4));
    // The oil hole parts it in two, and both are its own.
    let bottoms = mid.flats(2, 8.0);
    assert_eq!(bottoms.len(), 2);
    assert!(bottoms.iter().all(|face| other.own.contains(face)));
    let holes: Vec<&Hole> = stack.holes().chain([&other]).collect();
    let reach = reaches(&parts, &stack, &holes)[0];
    assert_eq!(width(&reach), (mm(13.5), mm(15.0)));
}
