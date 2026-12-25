//! A hole of a finished body read from its wall alone (`silico_core::bolted::hole`;
//! docs/design/bolted-joints.md, sections 2.3 and 4.3), each body cut by the real kernel:
//! faces in pieces read as one, a hole that ends unevenly, narrows, or has a rounded mouth, a
//! thread that something cuts, the wider parts a hole goes out through, and the holes that are
//! a screw's neighbours whether or not their own joints fit. Every expected value is by hand,
//! from the bodies' own sizes.

use super::bolted_parts::{
    AT, Part, bar, cone, engaged, hole, mm, one, reaches, read, rod, tapped, tapped_reach,
    thicknesses, wall, whole_to,
};
use silico_core::bolted::hole::{Hole, Wall, Wider};
use silico_core::bolted::reach::{Bound, Reach};
use silico_core::bolted::stack::{Fault, Foot, Side, Stack};
use silico_core::document::Length;
use silico_kernel::{Primitive, Shape, boolean, fillet, make, make_faces, prism, translate};
use silico_protocol::{BooleanOp, Curve, EdgeCurve, FaceRegions, Region, SketchPlane, Surface};

/// What a plate's reach says of its width.
fn width(reach: &Reach) -> (Length, Length) {
    (reach.edge, reach.width)
}

/// `part` cut in two along y = 20, through the hole at [`AT`] and its seam, and joined again:
/// every face that crosses there is in two pieces.
fn halved(part: &Part) -> Part {
    let half = |low: f64| {
        let away = Part::block([-200.0, low, -200.0], [400.0, 200.0, 400.0]);
        boolean(BooleanOp::Cut, &part.shape, &away.shape).unwrap()
    };
    let (near, far) = (half(AT[1]), half(AT[1] - 200.0));
    Part::of(near).and(&far.shape)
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
    let corners = [[0.0, 0.0], [60.0, 0.0], [60.0, 26.0], [0.0, 20.0]];
    let sides = (0..4).map(|n| Curve::Line {
        start: corners[n],
        end: corners[(n + 1) % 4],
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
        // The wall, and both halves of the top and of the underside.
        assert_eq!(stack.plates[0].hole.own.len(), 5);
    }

    let post = pads(-30.0, 30.0).bored(AT, 3.4, -20.0, 1.0);
    let lid = bar(0.0, 10.0, 4.5);
    let stack = one(&[(&lid, 4.5), (&post, 3.4)], 8.0, true).unwrap();
    let holes: Vec<&Hole> = stack.holes().collect();
    let under = tapped_reach(&[&lid, &post], tapped(&stack), &holes);
    assert_eq!(width(&under), (mm(20.0), mm(40.0)));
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
        assert_eq!((foot.through, &foot.cuts), (false, &vec![]));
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
        let wider: Vec<_> = stack
            .plates
            .iter()
            .map(|plate| plate.wider.clone())
            .collect();
        let head = &stack.head;
        (
            thicknesses(stack),
            (head.inner, head.room, head.wider.clone()),
            wider,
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
            let ends = (foot.from, foot.to, foot.through);
            assert_eq!(ends, (mm(from), Some(mm(14.0)), false), "{what}");
            assert_eq!(foot.cuts, [], "{what}");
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
    assert!(stack.plates[0].hole.own.contains(&slope(&spot)));

    // With another plate on the slope, spotfaced or not, there's no flat face to meet it.
    let lid = bar(26.0, 36.0, 5.5);
    let plain = sloped().bored(AT, 5.5, -1.0, 30.0);
    for under in [&spot, &plain] {
        let found = one(&[(&lid, 5.5), (under, 5.5)], 10.0, false).unwrap_err();
        let uneven = Fault::NotFlat {
            wall: wall(1, under.round(AT, 5.5)),
            side: Side::Head,
            face: slope(under),
        };
        assert_eq!(found, [uneven]);
    }
    // A cap that fits on the spotface's floor meets that.
    let cap = Part::rod([20.0, 20.0, 20.0], [20.0, 20.0, 24.0], 9.0).bored(AT, 5.5, 19.0, 25.0);
    let stack = one(&[(&cap, 5.5), (&spot, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(20.0)]);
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
    let broken = |part: &Part, body: usize, side: Side| Fault::NotFlat {
        wall: wall(body, part.round(at, 5.5)),
        side,
        face: part.rounds(at, 9.0)[0],
    };
    let found = read(&above, &base).unwrap_err().faults;
    assert_eq!(found, [broken(&above, 0, Side::Nut)]);
    let found = read(&plate(0.0, 20.0), &below).unwrap_err().faults;
    assert_eq!(found, [broken(&below, 1, Side::Head)]);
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
    // To where OCCT has the curve the two walls cross in, which it fits.
    let near = |got: Length, want: f64| (got.mm() - want).abs() < 1e-5;
    let is_round = |part: &Part, face: Option<u32>, radius: f64| {
        let face = &part.description.faces[face.unwrap() as usize - 1];
        matches!(&face.surface, Surface::Cylinder { radius: its, .. } if (its - radius).abs() < 1e-9)
    };

    // Through a block 20 thick into a bore 16 across along its underside: 20 less its 8, and
    // no screw's too long.
    let bore = rod([-1.0, 20.0, 0.0], [61.0, 20.0, 0.0], 8.0);
    let into = bar(0.0, 20.0, 3.4).less(&bore);
    let (stack, to, cut, engaged) = has(&into);
    let foot = tapped(&stack);
    assert!(foot.through && foot.to.is_none(), "{foot:?}");
    assert!(
        near(to, 12.0) && is_round(&into, cut, 8.0),
        "{to:?} {cut:?}"
    );
    assert!(near(engaged, 12.0), "{engaged:?}");

    // The design's base, 16 deep, a hole 6 across drilled across it 8 down: 5 whole.
    let deep = || Part::block([0.0; 3], [60.0, 40.0, 20.0]).bored(AT, 3.4, 4.0, 21.0);
    let across = |z: f64, radius: f64| rod([-1.0, 20.0, z], [61.0, 20.0, z], radius);
    let cross = deep().less(&across(12.0, 3.0));
    let (stack, to, cut, engaged) = has(&cross);
    let foot = tapped(&stack);
    assert_eq!(
        (foot.from, foot.to, foot.through),
        (mm(0.0), Some(mm(16.0)), false)
    );
    assert!(
        near(to, 5.0) && is_round(&cross, cut, 3.0),
        "{to:?} {cut:?}"
    );
    assert!(near(engaged, 5.0), "{engaged:?}");

    // One 1 across, 15 down, is past the screw's tip.
    let (_, to, _, engaged) = has(&deep().less(&across(5.0, 0.5)));
    assert!(near(to, 14.5), "{to:?}");
    assert_eq!(engaged, mm(13.4));

    // Past a chamfer 1 deep the way is from the wall's own rim, and what counts, from where
    // the base starts: whole to 5, so 4 of it wall.
    let eased = cross.less(&cone(AT, (19.0, 3.4), (20.0, 4.4)));
    let (stack, to, _, engaged) = has(&eased);
    assert_eq!(tapped(&stack).from, mm(1.0));
    assert!(near(to, 5.0) && near(engaged, 4.0), "{to:?} {engaged:?}");

    // A cut nobody measured isn't one that's nowhere near.
    let foot = tapped(&stack);
    assert!(!foot.cuts.is_empty());
    assert_eq!(foot.whole_to(&[]), None);
    assert_eq!(foot.whole_to(&vec![f64::NAN; foot.cuts.len()]), None);
}

#[test]
fn the_wider_parts_of_a_sunk_head_are_a_face_each() {
    // 1.6 left under an M3's head, its counterbore 6.5 across and 3.4 deep; the same with its
    // mouth chamfered 0.6; and a funnel from 6.5 at its floor to 12.
    let part = |from, across, depth| Wider {
        from: mm(from),
        across: mm(across),
        depth: mm(depth),
    };
    let base = bar(-5.0, 0.0, 1.7);
    let plate = || bar(0.0, 5.0, 1.7);
    let sunk = || plate().bored(AT, 3.25, 1.6, 6.0);
    let deburred = sunk().less(&cone(AT, (4.4, 3.25), (5.0, 3.85)));
    let funnel = plate().less(&cone(AT, (1.6, 3.25), (5.0, 6.0)));
    for (cover, parts) in [
        (&sunk(), vec![part(6.5, 6.5, 3.4)]),
        (&deburred, vec![part(6.5, 6.5, 2.8), part(6.5, 7.7, 0.6)]),
        (&funnel, vec![part(6.5, 12.0, 3.4)]),
    ] {
        let stack = one(&[(cover, 1.7), (&base, 1.7)], 3.0, false).unwrap();
        assert_eq!(thicknesses(&stack), [mm(1.6), mm(5.0)]);
        assert_eq!(
            (&stack.head.wider, stack.head.room),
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
    for (what, base, face) in [
        ("coned", &coned, conical(&coned)),
        ("ball-ended", &ended, sphere(&ended)),
        ("rounded below", &floored, round(&floored)),
        ("beaded", &beaded, round(&beaded)),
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

    // A mouth rounded by 1 takes nothing from the plate, and the head bears past it.
    let base = bar(0.0, 12.0, 5.5);
    let mouth = eased(&bar(12.0, 20.0, 5.5), 5.5, 20.0, 1.0);
    let stack = one(&[(&mouth, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(12.0)]);
    assert_eq!((stack.head.inner, stack.head.wider), (mm(13.0), vec![]));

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
