//! A bolted joint's holes read off finished bodies (`silico_core::bolted::stack`, and
//! `reach`; docs/design/bolted-joints.md, sections 2 and 4.3), each body cut by the real
//! kernel: which holes take one screw, how thick each plate is at it, where a head or a nut
//! sits, how far a tapped hole's thread goes, and how far each plate reaches about it. Every
//! expected value is by hand, from the bodies' own sizes.

use std::f64::consts::PI;

use super::bolted_parts::{
    AT, Part, about, assert_at, bar, bar_of, bodies, cone, cornered, engaged, hole, hole_part, mm,
    one, reaches, read, read_across, rod, tapped, tapped_reach, thicknesses, wall,
};
use silico_core::bolted::hole::{Hole, Wall};
use silico_core::bolted::reach::{Bound, Edges};
use silico_core::bolted::stack::{Entry, Fault, Foot, HoleEnd, Near, Over, Side, Stack};
use silico_core::document::Angle;
use silico_kernel::{boolean, make_faces, point_distance, prism, translate};
use silico_protocol::{BooleanOp, Curve, ElementRef, FaceRegions, Region, SketchPlane, Surface};

#[test]
fn two_plates_and_a_nut_are_read_from_the_head() {
    let (base, cover) = (bar(0.0, 12.0, 5.5), bar(12.0, 20.0, 5.5));
    let stack = one(&[(&cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_at(stack.out, [0.0, 0.0, 1.0]);
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(12.0)]);
    assert_eq!(stack.head.face, cover.flat(2, 20.0));
    assert_at(stack.head.center, [20.0, 20.0, 20.0]);
    assert_eq!(stack.head.inner, mm(11.0));
    // The nearest side is 20 off, so a washer 40 across just fits.
    assert_eq!(stack.head.room, Some(mm(40.0)));
    assert!(stack.head.curved.is_empty());
    assert_eq!(stack.head.parts, []);
    let Foot::Nut(nut) = &stack.foot else {
        panic!("{:?}", stack.foot)
    };
    assert_eq!(nut.face, base.flat(2, 0.0));
    assert_at(nut.center, [20.0, 20.0, 0.0]);
    assert_eq!((nut.inner, nut.room), (mm(11.0), Some(mm(40.0))));
    assert_eq!(nut.wall, wall(1, base.round(AT, 5.5)));
    let hole = &stack.plates[0].hole;
    let mut opens = vec![cover.flat(2, 12.0), cover.flat(2, 20.0)];
    opens.sort_unstable();
    assert_eq!(
        (&hole.own, &hole.opens),
        (&vec![cover.round(AT, 5.5)], &opens)
    );
    // Its top and its underside don't meet.
    assert_eq!((hole.across, &hole.toe), (mm(11.0), &vec![]));
    assert_eq!(stack.plates[0].parts, [vec![], vec![]]);
    assert_at(stack.plates[0].ends[0], [20.0, 20.0, 20.0]);
    assert_at(stack.plates[0].ends[1], [20.0, 20.0, 12.0]);

    // Listed the other way, the head is under the base: which way a hole was drilled says
    // nothing of it.
    let turned = one(&[(&base, 5.5), (&cover, 5.5)], 10.0, false).unwrap();
    assert_at(turned.out, [0.0, 0.0, -1.0]);
    assert_eq!(thicknesses(&turned), [mm(12.0), mm(8.0)]);
    assert_at(turned.head.center, [20.0, 20.0, 0.0]);
}

#[test]
fn a_tapped_hole_gives_its_thread_from_where_its_plate_starts() {
    // The design's example: a cover 10 thick, ⌀9, on a base bored ⌀6.8, 16 deep to its
    // shoulder, with a drill's point under it.
    let base = Part::block([0.0; 3], [60.0, 40.0, 20.0])
        .bored(AT, 3.4, 4.0, 21.0)
        .less(&cone(AT, (2.0, 0.0), (4.0, 3.4)));
    let cover = bar(20.0, 30.0, 4.5);
    let stack = one(&[(&cover, 4.5), (&base, 3.4)], 8.0, true).unwrap();
    assert_eq!(thicknesses(&stack), [mm(10.0)]);
    let foot = tapped(&stack);
    assert_eq!((foot.from, foot.to), (mm(0.0), Some(mm(16.0))));
    assert_eq!(foot.end(&[]), Some(HoleEnd::Closed { at: mm(16.0) }));
    assert_eq!((&foot.cuts, &foot.parts), (&vec![], &vec![]));
    assert_eq!(foot.opening.face, base.flat(2, 20.0));
    assert!((foot.opening.radius - 3.4).abs() < 1e-12);
    assert_at(foot.opening.center, [20.0, 20.0, 20.0]);
    // A washer 1.6 thick under the head. An M8 × 25 threaded all along has 13.4 in; with 10
    // of thread, those 10; an M8 × 30 would reach 18.4, past the wall's end at 16.
    let has = |length, thread| engaged(&stack, length, thread, 1.6);
    assert_eq!(has(25.0, 25.0), mm(13.4));
    assert_eq!(has(25.0, 10.0), mm(10.0));
    assert_eq!(has(30.0, 30.0), mm(16.0));
    // 10 of thread from 8.4 to 18.4: 7.6 of it in the wall.
    assert_eq!(has(30.0, 10.0), mm(7.6));
    assert_eq!(has(11.6, 11.6), mm(0.0));
    assert_eq!(has(8.0, 8.0), mm(0.0));

    // The cover 15 thick: 8.4 of the M8 × 25, and 13.4 of an M8 × 30.
    let thick = bar(20.0, 35.0, 4.5);
    let stack = one(&[(&thick, 4.5), (&base, 3.4)], 8.0, true).unwrap();
    assert_eq!(engaged(&stack, 25.0, 25.0, 1.6), mm(8.4));
    assert_eq!(engaged(&stack, 30.0, 30.0, 1.6), mm(13.4));
    // A nut's joint has no thread in a plate.
    let nut = one(&[(&thick, 4.5), (&bar(0.0, 20.0, 4.5), 4.5)], 8.0, false).unwrap();
    assert_eq!(nut.engaged(mm(16.0), mm(50.0), mm(50.0), mm(1.6)), None);
}

#[test]
fn a_tapped_hole_that_goes_through_or_starts_past_a_chamfer_says_so() {
    let cover = bar(10.0, 20.0, 4.5);
    let through = bar(0.0, 10.0, 3.4);
    let stack = one(&[(&cover, 4.5), (&through, 3.4)], 8.0, true).unwrap();
    let foot = tapped(&stack);
    assert_eq!((foot.from, foot.to), (mm(0.0), Some(mm(10.0))));
    let open = HoleEnd::Open {
        at: mm(10.0),
        into: through.flat(2, 0.0),
    };
    assert_eq!(foot.end(&[]), Some(open));
    assert_eq!(engaged(&stack, 25.0, 25.0, 1.6), mm(10.0));

    // Its mouth opened to ⌀8.8 over 1 mm, 45°: 1 mm of it isn't wall, and the cover still
    // starts where it did.
    let mouth = bar(0.0, 10.0, 3.4).less(&cone(AT, (9.0, 3.4), (10.0, 4.4)));
    let stack = one(&[(&cover, 4.5), (&mouth, 3.4)], 8.0, true).unwrap();
    let foot = tapped(&stack);
    assert_eq!(thicknesses(&stack), [mm(10.0)]);
    assert_eq!((foot.from, foot.to), (mm(1.0), Some(mm(10.0))));
    assert!((foot.opening.radius - 4.4).abs() < 1e-9);
    assert!((foot.starts.radius - 3.4).abs() < 1e-12);
    assert_eq!(foot.parts, [hole_part(6.8, 8.8, 1.0)]);
    // 25 − 1.6 − 10 = 13.4 past where the base starts: the wall's 9 of it.
    assert_eq!(engaged(&stack, 25.0, 25.0, 1.6), mm(9.0));
    assert_eq!(engaged(&stack, 15.0, 15.0, 1.6), mm(2.4));

    // Relieved ⌀18 at its mouth, 3 deep: its thread starts 3 down.
    let relieved = bar(0.0, 10.0, 3.4).bored(AT, 9.0, 7.0, 11.0);
    let stack = one(&[(&cover, 4.5), (&relieved, 3.4)], 8.0, true).unwrap();
    let foot = tapped(&stack);
    assert_eq!((foot.from, foot.to), (mm(3.0), Some(mm(10.0))));
    assert_eq!(foot.parts, [hole_part(18.0, 18.0, 3.0)]);
    assert_eq!(engaged(&stack, 25.0, 25.0, 1.6), mm(7.0));
}

#[test]
fn a_sum_of_thicknesses_is_exact() {
    // 50 − (1.6 + 21.3) is 27.1, where floats give 27.099999999999998.
    let base = Part::block([0.0; 3], [60.0, 40.0, 40.0]).bored(AT, 3.4, 2.0, 41.0);
    let cover = bar(40.0, 61.3, 4.5);
    let stack = one(&[(&cover, 4.5), (&base, 3.4)], 8.0, true).unwrap();
    assert_eq!(thicknesses(&stack)[0].nm(), 21_300_000);
    assert_eq!(engaged(&stack, 50.0, 50.0, 1.6).nm(), 27_100_000);

    // Thirds of 10: each place is rounded once, from the head's seat, so they add up to it.
    let [a, b] = [10.0 / 3.0, 20.0 / 3.0];
    let plates = [bar(b, 10.0, 5.5), bar(a, b, 5.5), bar(0.0, a, 5.5)];
    let stack = one(&plates.each_ref().map(|part| (part, 5.5)), 10.0, false).unwrap();
    let nm: Vec<i64> = thicknesses(&stack).iter().map(|t| t.nm()).collect();
    assert_eq!(nm, [3_333_333, 3_333_334, 3_333_333]);
}

#[test]
fn a_chamfer_or_a_counterbore_where_plates_meet_changes_no_thickness() {
    // Both rims deburred by 0.5 where the plates meet: 8 and 12 still, and each says so.
    let cover = bar(12.0, 20.0, 5.5).less(&cone(AT, (12.0, 6.0), (12.5, 5.5)));
    let base = bar(0.0, 12.0, 5.5).less(&cone(AT, (11.5, 5.5), (12.0, 6.0)));
    let stack = one(&[(&cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(12.0)]);
    // The wall and the cone; and the two flat faces.
    let hole = &stack.plates[0].hole;
    assert_eq!((hole.own.len(), hole.opens.len()), (2, 2));
    let burr = || vec![hole_part(11.0, 12.0, 0.5)];
    assert_eq!(stack.plates[0].parts, [vec![], burr()]);
    assert_eq!(stack.plates[1].parts, [burr(), vec![]]);

    // The cover counterbored ⌀18 from below, 3 deep, on a base that doesn't fit in it.
    let cover = bar(12.0, 20.0, 5.5).bored(AT, 9.0, 11.0, 15.0);
    let base = bar(0.0, 12.0, 5.5);
    let stack = one(&[(&cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(12.0)]);
    assert_eq!(stack.head.parts, []);
    // What it presses on the base with starts 9 out, and the plate says so.
    let relief = vec![hole_part(18.0, 18.0, 3.0)];
    assert_eq!(stack.plates[0].parts, [vec![], relief]);
    assert_eq!(stack.plates[1].parts, [vec![], vec![]]);
    // The wall, and the counterbore's floor and wall; and the two flat faces.
    let hole = &stack.plates[0].hole;
    assert_eq!((hole.own.len(), hole.opens.len()), (3, 2));

    // Under the head a chamfer is in the seat's inner edge, and the plate has it too.
    let cover = bar(12.0, 20.0, 5.5).less(&cone(AT, (19.5, 5.5), (20.0, 6.0)));
    let stack = one(&[(&cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(stack.head.inner, mm(12.0));
    assert_eq!(stack.plates[0].hole.across, mm(11.0));
    assert_eq!(stack.plates[0].parts, [burr(), vec![]]);
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(12.0)]);
}

#[test]
fn each_wider_part_past_the_floor_a_head_sits_on_is_said() {
    let base = bar(-12.0, 0.0, 5.5);
    let sunk = |cover: &Part| one(&[(cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    // ⌀18, 10.6 deep in 20: 9.4 left under the head.
    let once = bar(0.0, 20.0, 5.5).bored(AT, 9.0, 9.4, 21.0);
    let stack = sunk(&once);
    assert_eq!(thicknesses(&stack), [mm(9.4), mm(12.0)]);
    assert_at(stack.head.center, [20.0, 20.0, 9.4]);
    assert_eq!(stack.head.inner, mm(11.0));
    assert_eq!(stack.head.room, Some(mm(18.0)));
    assert_eq!(stack.head.parts, [hole_part(18.0, 18.0, 10.6)]);
    assert_eq!(stack.plates[0].parts, [vec![], vec![]]);
    // The wall, and the counterbore's floor and wall; and the two flat faces.
    let hole = &stack.plates[0].hole;
    assert_eq!((hole.own.len(), hole.opens.len()), (3, 2));
    assert_at(stack.plates[0].ends[0], [20.0, 20.0, 9.4]);

    // The same at the bottom of a recess ⌀30, 5 deep: 4.4 left, two parts, each its own.
    let twice = bar(0.0, 20.0, 5.5)
        .bored(AT, 15.0, 15.0, 21.0)
        .bored(AT, 9.0, 4.4, 16.0);
    let stack = sunk(&twice);
    assert_eq!(thicknesses(&stack), [mm(4.4), mm(12.0)]);
    assert_eq!(stack.head.room, Some(mm(18.0)));
    let parts = [hole_part(18.0, 18.0, 10.6), hole_part(30.0, 30.0, 5.0)];
    assert_eq!(stack.head.parts, parts);

    // The chamfer at a counterbore's mouth is a part of its own, 20 across at its widest.
    let eased =
        bar(0.0, 20.0, 5.5)
            .bored(AT, 9.0, 9.4, 21.0)
            .less(&cone(AT, (19.0, 9.0), (20.0, 10.0)));
    let stack = sunk(&eased);
    let parts = [hole_part(18.0, 18.0, 9.6), hole_part(18.0, 20.0, 1.0)];
    assert_eq!(stack.head.parts, parts);
    // One cut in two passes, 1 out in 2 up, is one face of it; and two slopes are two.
    let passes = |to: f64| {
        let once = bar(0.0, 20.0, 5.5).bored(AT, 9.0, 9.4, 21.0);
        let once = once.less(&cone(AT, (18.0, 9.0), (19.0, 9.5)));
        once.less(&cone(AT, (19.0, 9.5), (20.0, to)))
    };
    let sunk_in = hole_part(18.0, 18.0, 8.6);
    let one_slope = [sunk_in, hole_part(18.0, 20.0, 2.0)];
    assert_eq!(sunk(&passes(10.0)).head.parts, one_slope);
    let two = [
        sunk_in,
        hole_part(18.0, 19.0, 1.0),
        hole_part(19.0, 22.0, 1.0),
    ];
    assert_eq!(sunk(&passes(11.0)).head.parts, two);
    // And a funnel is one part, as wide as it opens to.
    let funnel = bar(0.0, 20.0, 5.5).less(&cone(AT, (9.4, 9.0), (20.0, 14.0)));
    assert_eq!(sunk(&funnel).head.parts, [hole_part(18.0, 28.0, 10.6)]);

    // A nut sinks as a head does.
    let deep = bar(0.0, 20.0, 5.5).bored(AT, 9.0, -1.0, 10.6);
    let top = bar(20.0, 32.0, 5.5);
    let stack = one(&[(&top, 5.5), (&deep, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(12.0), mm(9.4)]);
    let Foot::Nut(nut) = &stack.foot else {
        panic!("{:?}", stack.foot)
    };
    assert_eq!(nut.parts, [hole_part(18.0, 18.0, 10.6)]);
}

/// The one screw through a hole 11 across at [`AT`] in each of two plates, by the lowest
/// length of its wall there, its head and its nut as wide as said.
fn as_wide(upper: &Part, lower: &Part, head: f64, nut: f64) -> Stack {
    let lowest = |body: usize, part: &Part| {
        let walls = part.rounds_down(AT, 5.5);
        Entry::Walls(vec![wall(body, *walls.last().unwrap())])
    };
    let listed = [lowest(0, upper), lowest(1, lower)];
    let stacks = read_across(&[upper, lower], &listed, 10.0, head, Some(nut));
    stacks.unwrap().remove(0)
}

#[test]
fn a_head_goes_down_to_the_deepest_floor_that_takes_it_and_no_farther() {
    // Plates 20 thick, a hole 11 across through each.
    let base = bar(-12.0, 0.0, 5.5);
    let plain = || bar(0.0, 20.0, 5.5);
    let sunk = |radius: f64| plain().bored(AT, radius, 9.4, 21.0);
    let undercut = sunk(9.0).bored(AT, 9.5, 9.4, 10.4);
    let relieved = plain().bored(AT, 9.0, 5.0, 15.0);
    let opened = plain().bored(AT, 9.0, 5.0, 15.0).bored(AT, 6.0, 15.0, 21.0);
    let recessed = sunk(9.0).bored(AT, 15.0, 15.0, 21.0);
    // Each plate, the head's width, where it sits, its seat's inner edge, and the floor it's
    // over, if it is: how far up that is, and how wide it opens.
    let on_floor = |part, head| (part, head, 9.4, 11.0, None::<(f64, f64)>);
    let over = |part, head, at, inner, floor| (part, head, at, inner, Some(floor));
    for (what, (part, head, at, inner, floor)) in [
        ("undercut at its foot", on_floor(&undercut, 18.0)),
        (
            "with a ring's groove",
            on_floor(&sunk(9.0).bored(AT, 9.5, 14.0, 15.0), 18.0),
        ),
        ("in a recess", on_floor(&recessed, 18.0)),
        // A relief in the middle of a hole as wide past it is no floor; and past it wider, no
        // head goes down to it, if a narrow one would.
        ("relieved", (&relieved, 18.0, 20.0, 11.0, None)),
        ("opened", over(&opened, 18.0, 20.0, 12.0, (5.0, 12.0))),
        ("opened, narrow", (&opened, 12.0, 5.0, 11.0, None)),
        (
            "stepped",
            over(
                &plain().bored(AT, 6.0, 10.0, 21.0),
                18.0,
                20.0,
                12.0,
                (10.0, 12.0),
            ),
        ),
        // Wider than a floor's opening by a half, or by a nanometre.
        ("tight", over(&sunk(8.75), 18.0, 20.0, 17.5, (9.4, 17.5))),
        (
            "tight by a hair",
            over(&sunk(9.0), 18.000_001, 20.0, 18.0, (9.4, 18.0)),
        ),
        (
            "undercut, a washer",
            over(&undercut, 20.0, 20.0, 18.0, (9.4, 18.0)),
        ),
        (
            "in a recess, a washer",
            over(&recessed, 20.0, 15.0, 18.0, (9.4, 18.0)),
        ),
    ] {
        let stack = as_wide(part, &base, head, 15.0);
        assert_eq!(thicknesses(&stack), [mm(at), mm(12.0)], "{what}");
        let seat = &stack.head;
        let is = (seat.face, seat.inner);
        // An undercut's floor is in two pieces, and called by the first.
        assert_eq!(is, (part.flats(2, at)[0], mm(inner)), "{what}");
        let floor = floor.map(|(up, opening)| Over {
            face: part.flats(2, up)[0],
            opening: mm(opening),
            below: mm(at - up),
        });
        assert_eq!(seat.over, floor, "{what}");
    }
    // What's in the plate's thickness is under the seat, and what's past that the seat's.
    let washer = as_wide(&recessed, &base, 20.0, 15.0);
    assert_eq!(
        washer.plates[0].parts,
        [vec![hole_part(18.0, 18.0, 5.6)], vec![]]
    );
    assert_eq!(washer.head.parts, [hole_part(30.0, 30.0, 5.0)]);
    // The undercut leaves it the more room.
    let room = |part: &Part| as_wide(part, &base, 18.0, 15.0).head.room;
    assert_eq!(room(&undercut), Some(mm(19.0)));

    // A nut 16 across its flats is 32 / √3 across its corners, to the nanometre above that.
    let top = bar(20.0, 32.0, 5.5);
    for (across, thick) in [(18.475_209, 9.4), (18.475_208, 20.0)] {
        let sunk = plain().bored(AT, across / 2.0, -1.0, 10.6);
        let stack = as_wide(&top, &sunk, 15.0, 18.475_209);
        assert_eq!(thicknesses(&stack), [mm(12.0), mm(thick)]);
        let Foot::Nut(nut) = &stack.foot else {
            panic!("{:?}", stack.foot)
        };
        let over = Over {
            face: sunk.flat(2, 10.6),
            opening: mm(across),
            below: mm(10.6),
        };
        assert_eq!(nut.over, (thick > 10.0).then_some(over), "{across}");
    }
}

#[test]
fn a_plate_that_fits_in_the_others_counterbore_meets_its_floor() {
    // A block 100 × 100 × 30, ⌀11 through it at (20, 20) of a frame moved to its middle, in
    // a round recess ⌀60, 20 deep.
    let block = Part::block([-30.0, -30.0, 0.0], [100.0, 100.0, 30.0])
        .bored(AT, 30.0, 10.0, 31.0)
        .bored(AT, 5.5, -1.0, 11.0);
    let round = |radius: f64, low: f64, high: f64| {
        let [x, y] = AT;
        let cap = Part::rod([x, y, low], [x, y, high], radius);
        cap.bored(AT, 5.5, low - 1.0, high + 1.0)
    };
    let meets = |cap: &Part| one(&[(cap, 5.5), (&block, 5.5)], 10.0, false);
    let apart = |by: f64| {
        move |found: Result<Stack, Vec<Fault>>| {
            let faults = found.unwrap_err();
            assert!(
                matches!(faults[..], [Fault::Apart { by: its, .. }] if its == mm(by)),
                "{faults:?}"
            );
        }
    };
    // A cap ⌀50, 4 thick, on the floor: 10 of the block under it, and what's past that is
    // round the cap, no part of the hole in those 10.
    let stack = meets(&round(25.0, 10.0, 14.0)).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(10.0)]);
    assert_eq!(stack.plates[1].parts, [vec![], vec![]]);
    assert_eq!(stack.head.room, Some(mm(50.0)));
    // The same level with the rim: 20 of air under it, and not clamped.
    apart(20.0)(meets(&round(25.0, 30.0, 34.0)));
    // Undercut 62 across at its foot, 1 high, as a register is, the recess opens no wider.
    let undercut = Part::block([-30.0, -30.0, 0.0], [100.0, 100.0, 30.0])
        .bored(AT, 30.0, 10.0, 31.0)
        .bored(AT, 31.0, 10.0, 11.0)
        .bored(AT, 5.5, -1.0, 11.0);
    let meets_it = |cap: &Part| one(&[(cap, 5.5), (&undercut, 5.5)], 10.0, false);
    let stack = meets_it(&round(25.0, 10.0, 14.0)).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(10.0)]);
    apart(20.0)(meets_it(&round(25.0, 30.0, 34.0)));
    apart(-20.0)(meets_it(&round(30.5, 10.0, 14.0)));
    // Exactly as wide as the recess, it fits; 4 nm wider, it doesn't, and overlaps the rim.
    let stack = meets(&round(30.0, 10.0, 14.0)).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(10.0)]);
    apart(-20.0)(meets(&round(30.000_002, 10.0, 14.0)));
    // ⌀80, on the rim.
    let stack = meets(&round(40.0, 30.0, 38.0)).unwrap();
    assert_eq!(thicknesses(&stack), [mm(8.0), mm(30.0)]);
    let recess = vec![hole_part(60.0, 60.0, 20.0)];
    assert_eq!(stack.plates[1].parts, [recess, vec![]]);

    // A square 42 wide has its corners 21√2 = 29.70 off, so it fits.
    let square = Part::block([-1.0, -1.0, 10.0], [42.0, 42.0, 4.0]).bored(AT, 5.5, 9.0, 15.0);
    let stack = meets(&square).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(10.0)]);
    // A round one no wider than the first cap, its hole 10 off its middle, goes 35 from the
    // screw, so it's on the rim.
    let aside = Part::rod([30.0, 20.0, 30.0], [30.0, 20.0, 34.0], 25.0).bored(AT, 5.5, 29.0, 35.0);
    let stack = meets(&aside).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(30.0)]);
    // The first cap with a notch of radius 8 in its rim goes no farther than it did, though
    // that arc's circle does, to 33.
    let key = rod([45.0, 20.0, 9.0], [45.0, 20.0, 15.0], 8.0);
    let stack = meets(&round(25.0, 10.0, 14.0).less(&key)).unwrap();
    assert_eq!(thicknesses(&stack), [mm(4.0), mm(10.0)]);
    // A slice of a leaning bar has ellipses for its outlines, whose way across isn't worked
    // out: taken not to fit, it's refused where a round one that size sits on the floor.
    let leaning = Part::rod([0.0, 20.0, -8.0], [40.0, 20.0, 32.0], 10.0);
    let slab = Part::block([-30.0, -30.0, 10.0], [100.0, 100.0, 4.0]);
    let slice = boolean(BooleanOp::Common, &leaning.shape, &slab.shape).unwrap();
    apart(-20.0)(meets(&Part::of(slice).bored(AT, 5.5, 9.0, 15.0)));

    // From the nut's side the same: the disc under a block recessed from below.
    let block = Part::block([-30.0, -30.0, 12.0], [100.0, 100.0, 20.0])
        .bored(AT, 30.0, 11.0, 17.0)
        .bored(AT, 5.5, 16.0, 33.0);
    let below = round(25.0, 7.0, 17.0);
    let stack = one(&[(&block, 5.5), (&below, 5.5)], 10.0, false).unwrap();
    assert_eq!(thicknesses(&stack), [mm(15.0), mm(10.0)]);

    // Of two floors, the deepest it fits: ⌀60 down to 20 in a block 40 thick, and ⌀30 in that
    // down to 10.
    let block = Part::block([-30.0, -30.0, 0.0], [100.0, 100.0, 40.0])
        .bored(AT, 30.0, 20.0, 41.0)
        .bored(AT, 15.0, 10.0, 21.0)
        .bored(AT, 5.5, -1.0, 11.0);
    let meets = |cap: &Part| one(&[(cap, 5.5), (&block, 5.5)], 10.0, false);
    // On the upper one, the ⌀30 under it is a part of the hole, 10 deep.
    let upper = meets(&round(25.0, 20.0, 24.0)).unwrap();
    assert_eq!(thicknesses(&upper), [mm(4.0), mm(20.0)]);
    let under = vec![hole_part(30.0, 30.0, 10.0)];
    assert_eq!(upper.plates[1].parts, [under, vec![]]);
    let lower = meets(&round(12.5, 10.0, 14.0)).unwrap();
    assert_eq!(thicknesses(&lower), [mm(4.0), mm(10.0)]);
    assert_eq!(lower.plates[1].parts, [vec![], vec![]]);
    // The small one held level with the upper floor has 10 of air under it.
    apart(10.0)(meets(&round(12.5, 20.0, 24.0)));
}

#[test]
fn plates_a_nanometre_apart_meet_and_two_nanometres_apart_do_not() {
    let base = bar(0.0, 12.0, 5.5);
    let over = |by: f64| {
        let cover = bar(12.0 + by, 20.0 + by, 5.5);
        one(&[(&cover, 5.5), (&base, 5.5)], 10.0, false)
    };
    // The cover ends where the base starts, so what's between them is the cover's.
    for (by, cover) in [(0.0, 8.0), (1e-6, 8.000_001), (-1e-6, 7.999_999)] {
        assert_eq!(
            thicknesses(&over(by).unwrap()),
            [mm(cover), mm(12.0)],
            "{by}"
        );
    }
    for by in [2e-6, -2e-6, 0.2, -0.2] {
        let faults = over(by).unwrap_err();
        let [Fault::Apart { walls, by: its }] = faults[..] else {
            panic!("{faults:?}")
        };
        assert_eq!(its, mm(by));
        assert_eq!(walls.map(|wall| wall.body), [0, 1]);
    }
}

#[test]
fn a_straight_screws_clearance_is_what_lets_holes_stand_apart() {
    // ⌀9 over a tapped hole for an M8: 0.5 apart at most.
    let base = bar(0.0, 20.0, 3.4);
    let bodies = |off: [f64; 2]| {
        let at = [AT[0] + off[0], AT[1] + off[1]];
        let cover = Part::block([0.0, 0.0, 20.0], [60.0, 40.0, 10.0]).bored(at, 4.5, 19.0, 31.0);
        let walls = [
            vec![wall(0, cover.round(at, 4.5))],
            vec![wall(1, base.round(AT, 3.4))],
        ];
        (cover, walls)
    };
    // Straight out, and turned 30° in the plane.
    for [x, y] in [[1.0, 0.0], [0.866_025_403_784_438_6, 0.5]] {
        let off = |by: f64| [x * by, y * by];
        for by in [0.499_999, 0.5] {
            let (cover, walls) = bodies(off(by));
            let read = read(&[&cover, &base], &walls, 8.0, true);
            assert!(read.is_ok(), "{by} along {x}, {y}: {read:?}");
        }
        let (cover, walls) = bodies(off(0.500_001));
        let misread = read(&[&cover, &base], &walls, 8.0, true).unwrap_err();
        let near = Near {
            wall: walls[0][0],
            apart: mm(0.500_001),
            allowed: mm(0.5),
        };
        let expected = Fault::NoPartner {
            wall: walls[1][0],
            among: 0,
            nearest: Some(near),
        };
        assert_eq!(misread.faults, [expected]);
        assert_eq!(misread.paired, [vec![], vec![]]);
        assert_eq!(misread.stacks, [None]);
    }
    // `off` along x from a hole of `radius`, tapped or not, a cover's ⌀9.
    let over = |off: f64, radius: f64, tapped: bool| {
        let (cover, walls) = bodies([off, 0.0]);
        let base = bar(0.0, 20.0, radius);
        let walls = [walls[0].clone(), vec![wall(1, base.round(AT, radius))]];
        read(&[&cover, &base], &walls, 8.0, tapped)
    };
    // A tapped hole holds its screw on its axis though it's drilled 0.4 over: 0.6 is past the
    // cover's 0.5.
    let faults = over(0.6, 4.2, true).unwrap_err().faults;
    let [
        Fault::NoPartner {
            nearest: Some(near),
            ..
        },
    ] = faults[..]
    else {
        panic!("{faults:?}")
    };
    assert_eq!((near.apart, near.allowed), (mm(0.6), mm(0.5)));
    // And one too small for its screw takes nothing from what the other allows.
    assert!(over(0.4, 3.5, false).is_ok());
}

#[test]
fn three_holes_each_near_the_others_may_leave_no_place_for_a_straight_screw() {
    // ⌀9 for an M8, their middles the corners of a triangle: each pair allows 1. With sides
    // of 0.9 the corners are 0.9/√3 = 0.519615 from its middle, past the 0.5 each allows;
    // with 0.86, 0.496521.
    let plates = |side: f64| {
        let height = side * 3f64.sqrt() / 2.0;
        let corners = [[0.0, 0.0], [side, 0.0], [side / 2.0, height]];
        [0.0, 10.0, 20.0].map(|low| {
            let [dx, dy] = corners[(low / 10.0) as usize];
            let at = [AT[0] + dx, AT[1] + dy];
            let plate = Part::block([0.0, 0.0, low], [60.0, 40.0, 10.0]);
            let plate = plate.bored(at, 4.5, low - 1.0, low + 11.0);
            let face = plate.round(at, 4.5);
            (plate, face)
        })
    };
    let read = |plates: &[(Part, u32); 3]| {
        let parts: Vec<&Part> = plates.iter().rev().map(|(part, _)| part).collect();
        let faces = (0..).zip(plates.iter().rev());
        let walls: Vec<Vec<Wall>> = faces.map(|(n, (_, face))| vec![wall(n, *face)]).collect();
        (read(&parts, &walls, 8.0, false), walls.concat())
    };
    let (found, walls) = read(&plates(0.9));
    let found = found.unwrap_err();
    assert_eq!(found.faults, [Fault::NoPlace(walls)]);
    // What it was given is nothing to offer it.
    assert_eq!(found.paired, [vec![], vec![], vec![]]);
    let (found, _) = read(&plates(0.86));
    assert_eq!(thicknesses(&found.unwrap()[0]), [mm(10.0); 3]);
}

#[test]
fn holes_with_no_partner_are_named_and_the_ones_that_pair_offered() {
    // Eight holes 20 apart over four 40 apart.
    let hole = |n: u32| [20.0 + 20.0 * f64::from(n), 20.0];
    let block = |low: f64| Part::block([0.0, 0.0, low], [180.0, 40.0, 10.0]);
    let bored = |part: Part, n: u32, low: f64| part.bored(hole(n), 4.5, low - 1.0, low + 11.0);
    let cover = (0..8).fold(block(10.0), |part, n| bored(part, n, 10.0));
    let base = [0, 2, 4, 6]
        .into_iter()
        .fold(block(0.0), |part, n| bored(part, n, 0.0));
    let over: Vec<Wall> = (0..8).map(|n| wall(0, cover.round(hole(n), 4.5))).collect();
    let under: Vec<Wall> = (0..4)
        .map(|n| wall(1, base.round(hole(2 * n), 4.5)))
        .collect();
    let misread = read(&[&cover, &base], &[over.clone(), under.clone()], 8.0, false).unwrap_err();
    // Each of the four between: the nearest is 20 off, the first of the two as near, and an
    // M8 in two ⌀9 holes allows 1. The last has the one.
    let alone = |n: usize, to: usize| Fault::NoPartner {
        wall: over[n],
        among: 1,
        nearest: Some(Near {
            wall: under[to],
            apart: mm(20.0),
            allowed: mm(1.0),
        }),
    };
    assert_eq!(
        misread.faults,
        [alone(1, 0), alone(3, 1), alone(5, 2), alone(7, 3)]
    );
    let pairs: Vec<Wall> = [0, 2, 4, 6].map(|n| over[n]).to_vec();
    assert_eq!(misread.paired, [pairs.clone(), under.clone()]);
    // The four that pair are read all the same.
    let there: Vec<bool> = misread.stacks.iter().map(Option::is_some).collect();
    assert_eq!(there, [true, false, true, false, true, false, true, false]);
    // What it offers is a joint, its screws in the first plate's order.
    let listed = read(&[&cover, &base], &[pairs, under], 8.0, false).unwrap();
    let along: Vec<f64> = listed.iter().map(|stack| stack.head.center[0]).collect();
    assert_eq!(along.len(), 4);
    for (got, want) in along.iter().zip([20.0, 60.0, 100.0, 140.0]) {
        assert!((got - want).abs() < 1e-9, "{along:?}");
    }
}

#[test]
fn a_hole_off_parallel_says_by_how_much_and_from_which() {
    let cover = bar(10.0, 20.0, 5.5);
    let lean = 0.5f64.to_radians();
    let along = [30.0 * libm::sin(lean), 0.0, 30.0 * libm::cos(lean)];
    let foot = [20.0, 20.0, -10.0];
    let to = [foot[0] + along[0], foot[1], foot[2] + along[2]];
    let base = Part::block([0.0; 3], [60.0, 40.0, 10.0]).less(&rod(foot, to, 5.5));
    let leaning = base.face(|face| matches!(face.surface, Surface::Cylinder { .. }));
    let walls = [vec![wall(0, cover.round(AT, 5.5))], vec![wall(1, leaning)]];
    let misread = read(&[&cover, &base], &walls, 10.0, false).unwrap_err();
    let off = Fault::NotParallel {
        wall: walls[1][0],
        to: walls[0][0],
        angle: Angle::rounded(0.5).unwrap(),
    };
    // Said once, and not again of the cover's own hole, which has nothing to pair with.
    assert_eq!(misread.faults, [off]);

    // Of two over it, the nearer: the second of them, 20 along, in a base leaning there.
    let two = [AT, [40.0, 20.0]];
    let cover = bar(10.0, 20.0, 5.5).bored(two[1], 5.5, 9.0, 21.0);
    let foot = [40.0, 20.0, -10.0];
    let to = [foot[0] + along[0], foot[1], foot[2] + along[2]];
    let base = Part::block([0.0; 3], [60.0, 40.0, 10.0]).less(&rod(foot, to, 5.5));
    let leaning = base.face(|face| matches!(face.surface, Surface::Cylinder { .. }));
    let over = two.map(|at| wall(0, cover.round(at, 5.5)));
    let walls = [over.to_vec(), vec![wall(1, leaning)]];
    let misread = read(&[&cover, &base], &walls, 10.0, false).unwrap_err();
    let off = Fault::NotParallel {
        wall: walls[1][0],
        to: over[1],
        angle: Angle::rounded(0.5).unwrap(),
    };
    let alone = Fault::NoPartner {
        wall: over[0],
        among: 1,
        nearest: None,
    };
    assert_eq!(misread.faults, [off, alone]);
}

#[test]
fn walls_that_are_no_joints_are_refused_each_for_its_own_reason() {
    let cover = bar(30.0, 40.0, 5.5);
    let over = wall(0, cover.round(AT, 5.5));
    let faults = |part: &Part, others: &[Vec<Wall>]| {
        let entries = [vec![vec![over]], others.to_vec()].concat();
        read(&[&cover, part], &entries, 10.0, false)
            .unwrap_err()
            .faults
    };

    // A channel's two ears: one hole listed as one plate, and as two.
    let channel = Part::block([0.0; 3], [60.0, 40.0, 30.0])
        .less(&Part::block([-1.0, -1.0, 10.0], [51.0, 42.0, 10.0]).shape)
        .bored(AT, 5.5, -1.0, 31.0);
    let ears = channel.rounds(AT, 5.5);
    assert_eq!(ears.len(), 2);
    let high = |face: u32| channel.description.faces[face as usize - 1].centroid[2] > 15.0;
    let (upper, lower) = if high(ears[0]) {
        (wall(1, ears[0]), wall(1, ears[1]))
    } else {
        (wall(1, ears[1]), wall(1, ears[0]))
    };
    assert_eq!(
        faults(&channel, &[vec![upper, lower]]),
        [Fault::Split(vec![upper, lower])]
    );
    let one_body = Fault::OneBody([upper, lower]);
    assert_eq!(faults(&channel, &[vec![upper], vec![lower]]), [one_body]);
    // The same two as the first plate's.
    let misread = read(
        &[&channel, &cover],
        &[
            vec![wall(0, upper.face), wall(0, lower.face)],
            vec![wall(1, over.face)],
        ],
        10.0,
        false,
    );
    let split = Fault::Split(vec![wall(0, upper.face), wall(0, lower.face)]);
    assert_eq!(misread.unwrap_err().faults, [split]);

    // A flat face, and a peg's round one.
    let peg = Part::rod([20.0, 20.0, 0.0], [20.0, 20.0, 30.0], 5.5);
    let flat = wall(1, peg.flat(2, 0.0));
    assert_eq!(faults(&peg, &[vec![flat]]), [Fault::NoHole(flat)]);
    let shaft = wall(1, peg.round(AT, 5.5));
    assert_eq!(faults(&peg, &[vec![shaft]]), [Fault::NoHole(shaft)]);
    // The same standing on a plate; and a pin with both its ends chamfered.
    let standing = Part::block([0.0, 0.0, -10.0], [60.0, 40.0, 10.0]).and(&peg.shape);
    let pin = Part::rod([20.0, 20.0, 1.0], [20.0, 20.0, 29.0], 5.5)
        .and(&cone(AT, (0.0, 4.5), (1.0, 5.5)))
        .and(&cone(AT, (29.0, 5.5), (30.0, 4.5)));
    for part in [&standing, &pin] {
        let shaft = wall(1, part.round(AT, 5.5));
        assert_eq!(faults(part, &[vec![shaft]]), [Fault::NoHole(shaft)]);
    }

    // Two holes of one plate, 0.4 apart, that one screw would go through: what's left of each
    // wall is on the side away from the other, and its seam is not.
    let near = [20.4, 20.0];
    let drill = bar_of(
        [20.4, 20.0, -1.0],
        [20.4, 20.0, 31.0],
        5.6,
        [-1.0, 0.0, 0.0],
    );
    let twice = bar(0.0, 30.0, 5.5).less(&drill.shape);
    let two = [
        wall(1, twice.round(AT, 5.5)),
        wall(1, twice.round(near, 5.6)),
    ];
    assert_eq!(faults(&twice, &[two.to_vec()]), [Fault::Shared(two)]);
    // And with one drill they're two holes still, and not one in two pieces.
    let drill = bar_of(
        [20.4, 20.0, -1.0],
        [20.4, 20.0, 31.0],
        5.5,
        [-1.0, 0.0, 0.0],
    );
    let alike = bar(0.0, 30.0, 5.5).less(&drill.shape);
    let same = [
        wall(1, alike.round(AT, 5.5)),
        wall(1, alike.round(near, 5.5)),
    ];
    assert_eq!(faults(&alike, &[same.to_vec()]), [Fault::Shared(same)]);
    // The same two listed first, over one hole: said once, of the plate that has them.
    let two = two.map(|its| wall(0, its.face));
    let entries = [two.to_vec(), vec![wall(1, over.face)]];
    let misread = read(&[&twice, &cover], &entries, 10.0, false).unwrap_err();
    assert_eq!(misread.faults, [Fault::Shared(two)]);
    assert_eq!(misread.stacks, [None, None]);
}

#[test]
fn plates_listed_out_of_order_are_refused() {
    let (top, middle, bottom) = (
        bar(20.0, 30.0, 5.5),
        bar(10.0, 20.0, 5.5),
        bar(0.0, 10.0, 5.5),
    );
    let order = |parts: [&Part; 3]| one(&parts.map(|part| (part, 5.5)), 10.0, false);
    assert_eq!(
        thicknesses(&order([&top, &middle, &bottom]).unwrap()),
        [mm(10.0); 3]
    );
    let walls = [
        wall(1, bottom.round(AT, 5.5)),
        wall(2, middle.round(AT, 5.5)),
    ];
    let faults = order([&top, &bottom, &middle]).unwrap_err();
    assert_eq!(faults, [Fault::OutOfOrder(walls)]);
    // Past the second, the first is behind it: the way from the head is the first two's.
    let walls = [wall(1, bottom.round(AT, 5.5)), wall(2, top.round(AT, 5.5))];
    let faults = order([&middle, &bottom, &top]).unwrap_err();
    assert_eq!(faults, [Fault::OutOfOrder(walls)]);
}

#[test]
fn a_hole_that_does_not_open_in_a_flat_face_names_what_is_in_the_way() {
    let cover = bar(30.0, 40.0, 5.5);
    let faults = |base: &Part| one(&[(&cover, 5.5), (base, 5.5)], 10.0, false).unwrap_err();
    let closed = |base: &Part, face: u32| Fault::Closed {
        wall: wall(1, base.round(AT, 5.5)),
        side: Side::Nut,
        face,
    };
    let block = || Part::block([0.0; 3], [60.0, 40.0, 30.0]);
    // Blind, and flat at the bottom.
    let blind = block().bored(AT, 5.5, 10.0, 31.0);
    assert_eq!(faults(&blind), [closed(&blind, blind.flat(2, 10.0))]);
    // Blind, and a drill's point at the bottom.
    let drilled = block()
        .bored(AT, 5.5, 10.0, 31.0)
        .less(&cone(AT, (7.0, 0.0), (10.0, 5.5)));
    let point = drilled.face(|face| matches!(face.surface, Surface::Cone { .. }));
    assert_eq!(faults(&drilled), [closed(&drilled, point)]);
    // Through, and narrower lower down.
    let stepped = block()
        .bored(AT, 5.5, 10.0, 31.0)
        .bored(AT, 3.0, -1.0, 11.0);
    assert_eq!(faults(&stepped), [closed(&stepped, stepped.flat(2, 10.0))]);

    // The plate under the head is as closed. A chamber ⌀18 from 9.4 to 15 under a mouth
    // narrower than the hole below it: no head gets to its floor, nor a plate over a tapped
    // one's. From the mouth it's one hole all the way, as wide as that.
    let under = bar(-12.0, 0.0, 5.5);
    let over = |cover: &Part, face: u32| {
        let walls = [vec![wall(0, face)], vec![wall(1, under.round(AT, 5.5))]];
        read(&[cover, &under], &walls, 10.0, false).map_err(|reading| reading.faults)
    };
    let shut = |its: u32, side: Side, face: u32| {
        let wall = wall(0, its);
        vec![Fault::Closed { wall, side, face }]
    };
    let chamber = |radius: f64, mouth: f64| {
        bar(0.0, 20.0, mouth)
            .bored(AT, radius, -1.0, 10.0)
            .bored(AT, 9.0, 9.4, 15.0)
    };
    let part = chamber(5.5, 5.2);
    let low = part.round(AT, 5.5);
    let lip = shut(low, Side::Head, part.flat(2, 15.0));
    assert_eq!(over(&part, low), Err(lip));
    let whole = over(&part, part.round(AT, 5.2)).unwrap().remove(0);
    assert_eq!(thicknesses(&whole), [mm(20.0), mm(12.0)]);
    let past = vec![hole_part(18.0, 18.0, 5.6), hole_part(11.0, 11.0, 9.4)];
    assert_eq!(whole.plates[0].parts, [vec![], past]);
    let part = chamber(3.4, 3.0);
    let lid = bar(20.0, 30.0, 4.5);
    let listed = wall(1, part.round(AT, 3.4));
    let walls = [vec![wall(0, lid.round(AT, 4.5))], vec![listed]];
    let found = read(&[&lid, &part], &walls, 8.0, true).unwrap_err().faults;
    let closed = Fault::Closed {
        wall: listed,
        side: Side::Head,
        face: part.flat(2, 15.0),
    };
    assert_eq!(found, [closed]);
    // And a counterbore's wall listed for its hole's.
    let sunk = bar(0.0, 20.0, 5.5).bored(AT, 9.0, 9.4, 21.0);
    let wide = sunk.round(AT, 9.0);
    let floor = shut(wide, Side::Nut, sunk.flat(2, 9.4));
    assert_eq!(over(&sunk, wide), Err(floor));

    // A groove 6 across along its top, through one side of the hole's rim: past that are the
    // flat top and the groove, and it's the groove that's in the way.
    let grooved = bar(0.0, 20.0, 5.5).less(&rod([20.0, 20.0, 20.0], [-1.0, 20.0, 20.0], 3.0));
    let groove = grooved
        .face(|face| matches!(face.surface, Surface::Cylinder { radius, .. } if radius < 3.1));
    let its = grooved.round(AT, 5.5);
    let uneven = Fault::NotFlat {
        wall: wall(0, its),
        side: Side::Head,
        face: groove,
    };
    assert_eq!(over(&grooved, its), Err(vec![uneven]));

    // Across a round bar 40 thick, whose axis is along y: the head has nowhere flat.
    let bar_across = Part::rod([20.0, 0.0, 50.0], [20.0, 40.0, 50.0], 20.0);
    let bar_across = bar_across.bored(AT, 5.5, 20.0, 80.0);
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
    // With a spotface there, it has.
    let spot = bar_across.bored(AT, 8.0, 68.0, 80.0);
    let found = one(&[(&spot, 5.5), (&under, 5.5)], 10.0, false).unwrap_err();
    assert!(
        matches!(
            found[..],
            [Fault::NotFlat {
                side: Side::Nut,
                ..
            }]
        ),
        "{found:?}"
    );
}

#[test]
fn every_screw_at_fault_is_said_and_the_rest_read() {
    // Three holes 20 apart over a base: the first blind, the last narrower lower down.
    let at = [[20.0, 20.0], [40.0, 20.0], [60.0, 20.0]];
    let block = |low: f64| Part::block([0.0, 0.0, low], [80.0, 40.0, 10.0]);
    let bore = |part: Part, at: [f64; 2]| part.bored(at, 5.5, 9.0, 21.0);
    let cover = at.into_iter().fold(block(10.0), bore);
    let base = block(0.0)
        .bored(at[0], 5.5, 4.0, 11.0)
        .bored(at[1], 5.5, -1.0, 11.0)
        .bored(at[2], 5.5, 6.0, 11.0)
        .bored(at[2], 3.0, -1.0, 7.0);
    let walls = |n: usize, part: &Part| at.map(|at| wall(n, part.round(at, 5.5))).to_vec();
    let entries = [walls(0, &cover), walls(1, &base)];
    let reading = read(&[&cover, &base], &entries, 10.0, false).unwrap_err();
    let closed = |n: usize, z: f64| Fault::Closed {
        wall: entries[1][n],
        side: Side::Nut,
        face: base.flat(2, z),
    };
    assert_eq!(reading.faults, [closed(0, 4.0), closed(2, 6.0)]);
    let [None, Some(stack), None] = &reading.stacks[..] else {
        panic!("{:?}", reading.stacks)
    };
    assert_at(stack.head.center, [40.0, 20.0, 20.0]);
}

#[test]
fn a_wall_of_no_hole_keeps_no_other_screw_out() {
    // Two holes in a cover, and a base with a hole under the first alone, a flat face of it
    // listed for the second.
    let two = [AT, [40.0, 20.0]];
    let cover = bar(10.0, 20.0, 5.5).bored(two[1], 5.5, 9.0, 21.0);
    let over = two.map(|at| wall(0, cover.round(at, 5.5)));
    let under = |base: &Part| {
        let (its, flat) = (wall(1, base.round(AT, 5.5)), wall(1, base.flat(2, 10.0)));
        let entries = [over.to_vec(), vec![its, flat]];
        let reading = read(&[&cover, base], &entries, 10.0, false).unwrap_err();
        (its, flat, reading)
    };
    let (its, flat, reading) = under(&bar(0.0, 10.0, 5.5));
    // What the second lacks isn't said: it's likely the one that's listed wrong.
    assert_eq!(reading.faults, [Fault::NoHole(flat)]);
    let [Some(stack), None] = &reading.stacks[..] else {
        panic!("{:?}", reading.stacks)
    };
    assert_eq!(thicknesses(stack), [mm(10.0); 2]);
    assert_eq!(reading.paired, [vec![over[0]], vec![its]]);
    // What's wrong with the first is.
    let blind = Part::block([0.0; 3], [60.0, 40.0, 10.0]).bored(AT, 5.5, 4.0, 11.0);
    let (its, flat, reading) = under(&blind);
    let closed = Fault::Closed {
        wall: its,
        side: Side::Nut,
        face: blind.flat(2, 4.0),
    };
    assert_eq!(reading.faults, [Fault::NoHole(flat), closed]);

    // The same of the first plate, the base having both.
    let base = bar(0.0, 10.0, 5.5).bored(two[1], 5.5, -1.0, 11.0);
    let flat = wall(0, cover.flat(2, 20.0));
    let below = two.map(|at| wall(1, base.round(at, 5.5))).to_vec();
    let reading = read(&[&cover, &base], &[vec![flat, over[0]], below], 10.0, false);
    let reading = reading.unwrap_err();
    assert_eq!(reading.faults, [Fault::NoHole(flat)]);
    assert!(matches!(reading.stacks[..], [None, Some(_)]), "{reading:?}");
}

#[test]
fn a_slots_end_is_no_hole() {
    // A slot 11 wide, 15 between its ends' middles.
    let line = |start, end| Curve::Line { start, end };
    let end = |x: f64, from: f64, turns: [f64; 2]| Curve::Arc {
        center: [x, 20.0],
        start: [x, 20.0 + from],
        end: [x, 20.0 - from],
        radius: 5.5,
        start_angle: turns[0] * PI,
        end_angle: turns[1] * PI,
    };
    let regions = FaceRegions {
        plane: SketchPlane::Xy,
        regions: vec![Region {
            outer: vec![
                line([20.0, 14.5], [35.0, 14.5]),
                end(35.0, -5.5, [-0.5, 0.5]),
                line([35.0, 25.5], [20.0, 25.5]),
                end(20.0, 5.5, [0.5, 1.5]),
            ],
            holes: vec![],
        }],
    };
    let cutter = make_faces(&regions).unwrap().shape;
    let cutter = prism(&cutter, [0.0, 0.0, -1.0], [0.0, 0.0, 32.0]).unwrap();
    let slot = Part::block([0.0; 3], [60.0, 40.0, 30.0]).less(&cutter.shape);
    let cover = bar(30.0, 40.0, 5.5);
    let end = wall(1, slot.round(AT, 5.5));
    let found = one(&[(&cover, 5.5), (&slot, 5.5)], 10.0, false).unwrap_err();
    assert!(
        matches!(found[..], [Fault::NotFlat { wall, side: Side::Head, .. }] if wall == end),
        "{found:?}"
    );
    // Nothing closes it, though what it opens in at its bottom faces down as a lid on it would.
    assert_eq!(hole(&[&slot], 0, end.face).own, [end.face]);
    // Nor with a notch 10 high out of its open side, though the notch's floor faces up it.
    let notch = Part::block([14.0, 22.0, 10.0], [7.0, 5.0, 10.0]);
    let notched = slot.less(&notch.shape);
    let end = wall(1, notched.round(AT, 5.5));
    let found = one(&[(&cover, 5.5), (&notched, 5.5)], 10.0, false).unwrap_err();
    assert!(
        matches!(found[..], [Fault::NotFlat { wall, side: Side::Head, .. }] if wall == end),
        "{found:?}"
    );
    assert_eq!(hole(&[&notched], 0, end.face).own, [end.face]);
    // Cut 20 deep instead, its floor does.
    let cutter = translate(&cutter.shape, [0.0, 0.0, 11.0]).unwrap().shape;
    let blind = Part::block([0.0; 3], [60.0, 40.0, 30.0]).less(&cutter);
    let (end, floor) = (wall(1, blind.round(AT, 5.5)), blind.flat(2, 10.0));
    let closed = Fault::Closed {
        wall: end,
        side: Side::Nut,
        face: floor,
    };
    let found = one(&[(&cover, 5.5), (&blind, 5.5)], 10.0, false);
    assert_eq!(found.unwrap_err(), [closed]);
    let mut own = vec![end.face, floor];
    own.sort_unstable();
    assert_eq!(hole(&[&blind], 0, end.face).own, own);
    // And where the top steps down 2 along the slot's middle, so that its mouth is two arcs
    // that meet right over the middle of the floor's.
    let step = Part::block([-1.0, 20.0, 28.0], [62.0, 21.0, 3.0]);
    let stepped = blind.less(&step.shape);
    let its = stepped.round(AT, 5.5);
    let mut own = vec![its, stepped.flat(2, 10.0)];
    own.sort_unstable();
    assert_eq!(hole(&[&stepped], 0, its).own, own);
}

#[test]
fn a_plate_reaches_to_its_nearest_edge_from_the_holes_axis() {
    // 20 to the side, whatever's round the hole: plain, deburred by 0.5, or counterbored ⌀18.
    let base = bar(-12.0, 0.0, 5.5);
    let plain = bar(0.0, 20.0, 5.5);
    let eased = bar(0.0, 20.0, 5.5)
        .less(&cone(AT, (0.0, 6.0), (0.5, 5.5)))
        .less(&cone(AT, (19.5, 5.5), (20.0, 6.0)));
    let sunk = bar(0.0, 20.0, 5.5).bored(AT, 9.0, 9.4, 21.0);
    for cover in [&plain, &eased, &sunk] {
        let stack = one(&[(cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
        let holes: Vec<&Hole> = stack.holes().collect();
        assert_eq!(holes.len(), 2);
        let sides = [cover.flat(0, 0.0), cover.flat(1, 0.0), cover.flat(1, 40.0)];
        let side = Bound::Face(sides.into_iter().min().unwrap());
        let expected = (mm(20.0), mm(40.0), side);
        let reach = reaches(&[cover, &base], &stack, &holes)[0];
        assert_eq!((reach.edge, reach.width, reach.from), expected);
    }
}

#[test]
fn a_neighbouring_screw_halves_the_width_and_leaves_the_edge() {
    // Two 20 apart in plates 60 wide, 20 from one side: the plate's edge is 20 off the first
    // and 20 off the second, and the force of each has 10 on the other's side.
    let two = [[20.0, 30.0], [40.0, 30.0]];
    let plate = |low: f64| {
        let block = Part::block([0.0, 0.0, low], [60.0, 60.0, 10.0]);
        two.iter().fold(block, |part, &at| {
            part.bored(at, 5.5, low - 1.0, low + 11.0)
        })
    };
    let (cover, base) = (plate(10.0), plate(0.0));
    let walls = |n: usize, part: &Part| two.map(|at| wall(n, part.round(at, 5.5))).to_vec();
    let entries = [walls(0, &cover), walls(1, &base)];
    let parts = [&cover, &base];
    let stacks = read(&parts, &entries, 10.0, false).unwrap();
    let holes: Vec<&Hole> = stacks.iter().flat_map(Stack::holes).collect();
    assert_eq!(holes.len(), 4);
    for (n, stack) in stacks.iter().enumerate() {
        for (body, reach) in reaches(&parts, stack, &holes).into_iter().enumerate() {
            let other = entries[body][1 - n];
            let expected = (mm(20.0), mm(20.0), Bound::Screw(other));
            let reach = (reach.edge, reach.width, reach.from);
            assert_eq!(reach, expected, "screw {n}, plate {body}");
        }
    }
    // With the other's screw left out of the joints, its hole is an edge like another:
    // 20 − 5.5.
    let alone: Vec<&Hole> = stacks[0].holes().collect();
    let reach = reaches(&parts, &stacks[0], &alone)[0];
    let its = Bound::Face(entries[0][1].face);
    assert_eq!((reach.edge, reach.from), (mm(14.5), its));
}

#[test]
fn a_screw_across_or_in_line_is_no_neighbour() {
    // A bracket 40 wide: a foot 10 thick, its hole 20 from either side, and an upright 10
    // thick at x = 0, its hole along x, 40 up, 20 from either side and from the top.
    let foot = [50.0, 20.0];
    let bracket = Part::block([0.0; 3], [80.0, 40.0, 10.0])
        .and(&Part::block([0.0; 3], [10.0, 40.0, 60.0]).shape)
        .bored(foot, 5.5, -1.0, 11.0)
        .less(&rod([-1.0, 20.0, 40.0], [11.0, 20.0, 40.0], 5.5));
    let under = Part::block([0.0, 0.0, -10.0], [80.0, 40.0, 10.0]).bored(foot, 5.5, -11.0, 1.0);
    let wide = Part::block([-10.0, 0.0, 0.0], [10.0, 40.0, 60.0]).less(&rod(
        [-11.0, 20.0, 40.0],
        [1.0, 20.0, 40.0],
        5.5,
    ));
    let along_x = |part: &Part| {
        part.face(|face| {
            matches!(&face.surface, Surface::Cylinder { axis, .. }
                if axis.direction[0].abs() > 0.999)
        })
    };
    let parts = [&bracket, &under, &wide];
    let down = [
        vec![wall(0, bracket.round(foot, 5.5))],
        vec![wall(1, under.round(foot, 5.5))],
    ];
    let across = [
        vec![wall(0, along_x(&bracket))],
        vec![wall(2, along_x(&wide))],
    ];
    let down = read(&parts, &down, 10.0, false).unwrap();
    let across = read(&parts, &across, 10.0, false).unwrap();
    let holes: Vec<&Hole> = down[0].holes().chain(across[0].holes()).collect();
    for stack in [&down[0], &across[0]] {
        let reach = reaches(&parts, stack, &holes)[0];
        assert_eq!((reach.edge, reach.width), (mm(20.0), mm(40.0)));
        assert!(matches!(reach.from, Bound::Face(_)), "{reach:?}");
    }

    // A channel's two ears, 30 apart, each with a plate of its own: one line, two joints.
    let channel = Part::block([0.0; 3], [60.0, 40.0, 50.0])
        .less(&Part::block([-1.0, -1.0, 10.0], [51.0, 42.0, 30.0]).shape)
        .bored(AT, 5.5, -1.0, 51.0);
    let (above, below) = (bar(50.0, 58.0, 5.5), bar(-8.0, 0.0, 5.5));
    let parts = [&channel, &above, &below];
    let ear = |high: bool| {
        let face = channel.face(|face| about(face, AT, 5.5) && (face.centroid[2] > 25.0) == high);
        vec![wall(0, face)]
    };
    let own = |n: usize| vec![wall(n, parts[n].round(AT, 5.5))];
    let upper = read(&parts, &[own(1), ear(true)], 10.0, false).unwrap();
    let lower = read(&parts, &[own(2), ear(false)], 10.0, false).unwrap();
    let holes: Vec<&Hole> = upper[0].holes().chain(lower[0].holes()).collect();
    for stack in [&upper[0], &lower[0]] {
        for reach in reaches(&parts, stack, &holes) {
            assert_eq!((reach.edge, reach.width), (mm(20.0), mm(40.0)), "{reach:?}");
        }
    }
}

#[test]
fn a_tapped_plate_reaches_to_the_edge_of_the_face_it_is_pressed_on() {
    // A cover 60 wide on a post 16 wide, tapped in its middle: 8 to the post's edge, whatever
    // the cover's.
    let post = Part::block([12.0, 12.0, 0.0], [16.0, 16.0, 30.0]).bored(AT, 3.4, 10.0, 31.0);
    let cover = bar(30.0, 40.0, 4.5);
    let parts = [&cover, &post];
    let stack = one(&[(&cover, 4.5), (&post, 3.4)], 8.0, true).unwrap();
    let holes: Vec<&Hole> = stack.holes().collect();
    let reach = tapped_reach(&parts, tapped(&stack), &holes);
    assert_eq!((reach.edge, reach.width), (mm(8.0), mm(16.0)));
    let sides = [
        post.flat(0, 12.0),
        post.flat(0, 28.0),
        post.flat(1, 12.0),
        post.flat(1, 28.0),
    ];
    // Where it's nearest is on the first of those, level with the hole, in the face it's
    // pressed on.
    let level = [[12.0, 20.0], [28.0, 20.0], [20.0, 12.0], [20.0, 28.0]];
    let first = (0..4).min_by_key(|&n: &usize| sides[n]).unwrap();
    assert_eq!(reach.from, Bound::Face(sides[first]));
    assert_at(reach.at, [level[first][0], level[first][1], 30.0]);

    // A round post 30 across, the hole 5 off its middle; and an L's inner corner, 20 past the
    // hole along each side, nearer than the sides are, 30.
    let reach = |post: Part| {
        let post = post.bored(AT, 3.4, 10.0, 31.0);
        let stack = one(&[(&cover, 4.5), (&post, 3.4)], 8.0, true).unwrap();
        let holes: Vec<&Hole> = stack.holes().collect();
        tapped_reach(&[&cover, &post], tapped(&stack), &holes)
    };
    let post = reach(Part::rod([25.0, 20.0, 0.0], [25.0, 20.0, 30.0], 15.0));
    assert_eq!((post.edge, post.width), (mm(10.0), mm(20.0)));
    assert_at(post.at, [10.0, 20.0, 30.0]);
    let quarter = Part::block([40.0, 40.0, -1.0], [51.0, 51.0, 32.0]);
    let ell = Part::block([-10.0, -10.0, 0.0], [100.0, 100.0, 30.0]).less(&quarter.shape);
    let ell = reach(ell);
    assert_eq!((ell.edge, ell.width), (mm(28.284_271), mm(56.568_542)));
    assert_at(ell.at, [40.0, 40.0, 30.0]);

    // Two tapped holes 13 apart along a bar 20 wide: the edge is the bar's side, 10 off, and
    // not the other hole; and the force's cone ends on the face, so the width is 20.
    let other = [33.0, 20.0];
    let bar_under = Part::block([0.0, 10.0, 0.0], [60.0, 20.0, 30.0])
        .bored(AT, 3.4, 10.0, 31.0)
        .bored(other, 3.4, 10.0, 31.0);
    let cover = bar(30.0, 40.0, 4.5).bored(other, 4.5, 29.0, 41.0);
    let parts = [&cover, &bar_under];
    let entries = [
        vec![
            wall(0, cover.round(AT, 4.5)),
            wall(0, cover.round(other, 4.5)),
        ],
        vec![
            wall(1, bar_under.round(AT, 3.4)),
            wall(1, bar_under.round(other, 3.4)),
        ],
    ];
    let stacks = read(&parts, &entries, 8.0, true).unwrap();
    let holes: Vec<&Hole> = stacks.iter().flat_map(Stack::holes).collect();
    for stack in &stacks {
        let reach = tapped_reach(&parts, tapped(stack), &holes);
        assert_eq!((reach.edge, reach.width), (mm(10.0), mm(20.0)));
    }
    // A hole there that no screw takes is an edge: 13 − 3.4.
    let alone: Vec<&Hole> = stacks[0].holes().collect();
    let reach = tapped_reach(&parts, tapped(&stacks[0]), &alone);
    assert_eq!(reach.edge, mm(9.6));
    assert_eq!(reach.from, Bound::Face(entries[1][1].face));

    // A hole ⌀6 aslant at 45°, out of the face at x = 40: an ellipse, 20 − 3√2 off at its
    // nearest, where the sides are 20.
    let aslant = bar(0.0, 30.0, 3.4).less(&rod([33.0, 20.0, 23.0], [50.0, 20.0, 40.0], 3.0));
    let cover = bar(30.0, 40.0, 4.5);
    let stack = one(&[(&cover, 4.5), (&aslant, 3.4)], 8.0, true).unwrap();
    let holes: Vec<&Hole> = stack.holes().collect();
    let reach = tapped_reach(&[&cover, &aslant], tapped(&stack), &holes);
    assert_eq!((reach.edge, reach.width), (mm(15.757_359), mm(31.514_718)));
    let its = aslant
        .face(|face| matches!(face.surface, Surface::Cylinder { radius, .. } if radius < 3.1));
    assert_eq!(reach.from, Bound::Face(its));
    assert!(
        (reach.at[0] - 35.757_359_312_880_714).abs() < 1e-9,
        "{reach:?}"
    );
    // One nobody measured isn't one that's nowhere near.
    let edges = Edges::of(&bodies(&[&cover, &aslant]), tapped(&stack), &[]).unwrap();
    assert_eq!(edges.curved.len(), 1);
    assert_eq!(edges.reach(&[]), None);
    assert_eq!(edges.reach(&[(f64::NAN, [0.0; 3])]), None);
}

#[test]
fn room_is_to_the_nearest_of_lines_circles_and_arcs_and_a_curve_is_left_to_the_kernel() {
    let base = bar(-12.0, 0.0, 5.5);
    let room = |cover: &Part| {
        let stack = one(&[(cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
        (stack.head.room, stack.head.curved)
    };
    let [x, y] = AT;
    let disc = |middle: [f64; 2], radius: f64| {
        let [mx, my] = middle;
        Part::rod([mx, my, 0.0], [mx, my, 10.0], radius)
    };
    let bored = |part: Part| part.bored(AT, 5.5, -1.0, 11.0);
    // A round plate about its own hole; and one 50 in radius, the hole 30 off its middle.
    assert_eq!(room(&bored(disc(AT, 25.0))).0, Some(mm(50.0)));
    assert_eq!(room(&bored(disc([x - 30.0, y], 50.0))).0, Some(mm(40.0)));
    // A half of that: its straight side 30 off and the arc 20; and, the hole 10 off, the side.
    let half = |off: f64| {
        let cut = Part::block([x - off - 60.0, y - 60.0, -1.0], [60.0, 120.0, 12.0]);
        bored(disc([x - off, y], 50.0).less(&cut.shape))
    };
    assert_eq!(room(&half(30.0)).0, Some(mm(40.0)));
    assert_eq!(room(&half(10.0)).0, Some(mm(20.0)));
    // The arc of a rounded corner on its middle's far side is no nearer for that.
    assert_eq!(room(&cornered()), (Some(mm(60.0)), vec![]));

    // An L, the far quarter of a square 100 wide cut away, the hole `at` from its near corner.
    // At (20, 60) the side is 20 off, where the inner side's line, 10 off, stops short of the
    // hole. At (30, 30) the inner corner is nearest: 20√2, and never 20 to either's line.
    let ell = |at: [f64; 2]| {
        let (left, low) = (x - at[0], y - at[1]);
        let cut = Part::block([left + 50.0, low + 50.0, -1.0], [51.0, 51.0, 12.0]);
        let square = Part::block([left, low, 0.0], [100.0, 100.0, 10.0]);
        bored(square.less(&cut.shape))
    };
    assert_eq!(room(&ell([20.0, 60.0])).0, Some(mm(40.0)));
    assert_eq!(room(&ell([30.0, 30.0])).0, Some(mm(56.568_542)));

    // A hole drilled across the plate at 45°, ⌀6, coming out of its top at x = 40: an ellipse
    // there, 3√2 long either way along x, 20 − 3√2 from the screw. The room says it hasn't
    // measured it.
    let aslant = bar(0.0, 10.0, 5.5).less(&rod([20.0, 20.0, -10.0], [50.0, 20.0, 20.0], 3.0));
    let (known, curved) = room(&aslant);
    assert_eq!(known, Some(mm(40.0)));
    assert_eq!(curved.len(), 1);
    let from = [20.0, 20.0, 10.0];
    let far = point_distance(&aslant.shape, ElementRef::edge(curved[0]), from).unwrap();
    assert!(
        (far.distance - 15.757_359_312_880_714).abs() < 1e-9,
        "{far:?}"
    );
    // And in the plate it's nearer lower down, where the ellipse is about x = 30: 10 − 3√2.
    let parts = [&aslant, &base];
    let stack = one(&[(&aslant, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    let holes: Vec<&Hole> = stack.holes().collect();
    let reach = reaches(&parts, &stack, &holes)[0];
    assert_eq!(reach.edge, mm(5.757_359));
}
