//! The angle inside a body at an edge, from the edge's two sides.

use silico_protocol::{EdgeSide, EdgeSides};

use super::super::*;

/// The sides of an edge along y with an angle of cosine `c` and sine `s` inside it: the first
/// face flat, out along z and in along −x; the second turned down from it through the body.
fn corner(c: f64, s: f64) -> EdgeSides {
    EdgeSides {
        at: [0.0; 3],
        sides: [
            EdgeSide {
                face: 1,
                normal: [0.0, 0.0, 1.0],
                into: [-1.0, 0.0, 0.0],
            },
            EdgeSide {
                face: 2,
                normal: [s, 0.0, -c],
                into: [-c, 0.0, -s],
            },
        ],
    }
}

/// `sides` with the other face first.
fn swapped(mut sides: EdgeSides) -> EdgeSides {
    sides.sides.reverse();
    sides
}

#[test]
fn the_angle_inside_is_the_bodys_over_a_whole_turn() {
    // A box's edge, a smooth join, an L's inner corner, and a 3-4-5 triangle's angle in each
    // quarter: arccos 0.6 is 53.13010235415598°.
    let a = 53.130_102_354_155_98;
    for (c, s, want) in [
        (0.6, 0.8, a),
        (0.0, 1.0, 90.0),
        (-0.6, 0.8, 180.0 - a),
        (-1.0, 0.0, 180.0),
        (-0.6, -0.8, 180.0 + a),
        (0.0, -1.0, 270.0),
        (0.6, -0.8, 360.0 - a),
    ] {
        let sides = corner(c, s);
        assert_eq!(sides.fault(), None, "{want}°");
        let angle = inside_angle(&sides).unwrap();
        assert!((angle - want).abs() < 1e-12, "{angle}°, not {want}°");
        // The same bits whichever face is first.
        assert_eq!(inside_angle(&swapped(sides)), Some(angle), "{want}°");
    }
    // A face's own seam: one normal, the ways opposite.
    let mut seam = corner(-1.0, 0.0);
    seam.sides[1].face = 1;
    assert_eq!(inside_angle(&seam), Some(180.0));
}

#[test]
fn faces_all_but_on_each_other_have_no_angle_to_tell() {
    // A slope of 1 in 5,000 is 0.01146°, and of 1 in 6,000 0.00955°: either side of 0.01°.
    // Its cosine is 1 to 2e-8, which moves the angle by nothing.
    for (sine, told) in [(1.0 / 5000.0, true), (1.0 / 6000.0, false), (0.0, false)] {
        for (sine, whole) in [(sine, 0.0), (-sine, 360.0)] {
            let sides = corner(1.0, sine);
            let angle = inside_angle(&sides);
            assert_eq!(angle.is_some(), told, "{sine}: {angle:?}");
            assert_eq!(inside_angle(&swapped(sides)), angle);
            if let Some(angle) = angle {
                let want = whole + sine * 180.0 / std::f64::consts::PI;
                assert!((angle - want).abs() < 1e-8, "{angle}°, not {want}°");
            }
        }
    }
    // Nor do sides that aren't numbers.
    assert_eq!(inside_angle(&corner(f64::NAN, 1.0)), None);
}
