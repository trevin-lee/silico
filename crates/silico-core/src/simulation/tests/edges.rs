//! The angle inside a body at an edge, from the edge's two sides.

use silico_protocol::{EdgeSide, EdgeSides, Refusal, SidesTrouble};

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
    // Nor where the faces aren't quite square to one line, as at an edge drawn roughly.
    let mut rough = corner(0.6, 0.8);
    rough.sides[1].into = [-0.6, 5e-7, -0.8 + 4e-7];
    assert_eq!(inside_angle(&swapped(rough)), inside_angle(&rough));
    // A face's own seam: one normal, the ways opposite.
    let mut seam = corner(-1.0, 0.0);
    seam.sides[1].face = 1;
    assert_eq!(inside_angle(&seam), Some(180.0));
}

#[test]
fn faces_all_but_on_each_other_have_no_angle_to_tell() {
    // A slope of 1 in 500 is 0.1146°, and of 1 in 600 0.0955°: either side of 0.1°. Its
    // angle is its arctangent, by its series, x − x³/3.
    for (slope, told) in [(1.0 / 500.0, true), (1.0 / 600.0, false), (0.0, false)] {
        for (slope, whole) in [(slope, 0.0), (-slope, 360.0)] {
            let sides = corner(1.0, slope);
            let angle = inside_angle(&sides);
            assert_eq!(angle.is_some(), told, "{slope}: {angle:?}");
            assert_eq!(inside_angle(&swapped(sides)), angle);
            if let Some(angle) = angle {
                let turned = slope - slope * slope * slope / 3.0;
                let want = whole + turned * 180.0 / std::f64::consts::PI;
                assert!((angle - want).abs() < 1e-10, "{angle}°, not {want}°");
            }
        }
    }
    // Nor do sides that aren't numbers.
    assert_eq!(inside_angle(&corner(f64::NAN, 1.0)), None);
}

#[test]
fn why_an_edge_has_no_sides_is_data_and_no_other_errors_reason_is_taken_for_it() {
    use crate::worker::failure_error;
    let failed = |op, refusal| failure_error(op, silico_protocol::Failure::new(refusal));
    // A pinched solid's edge, on four sides of which faces lie, and a piece numbered for the
    // wrong edge: a warning tells one from the other, and from an edge there isn't.
    for trouble in [
        SidesTrouble::NotTwo { sides: 4 },
        SidesTrouble::Off {
            distance: 5.0,
            tolerance: 1e-7,
            vertex_tolerance: 1e-7,
        },
    ] {
        let refusal = Refusal::EdgeSidesRefused { edge: 5, trouble };
        assert_eq!(sides_trouble(&failed("EdgeSides", refusal)), Some(trouble));
    }
    let missing = Refusal::ElementMissing {
        parameter: "edge".to_owned(),
        element: silico_protocol::ElementRef::edge(13),
        count: 12,
    };
    assert_eq!(sides_trouble(&failed("EdgeSides", missing)), None);
    let undrafted = Refusal::DraftAddRefused {
        face: 2,
        status: silico_protocol::DraftStatus::NoError,
        problem: None,
    };
    assert_eq!(sides_trouble(&failed("Draft", undrafted)), None);
    let edge = Refusal::EdgeSidesRefused {
        edge: 5,
        trouble: SidesTrouble::Degenerate,
    };
    // A draft's failure is kept too, so the operation is what tells them apart.
    assert_eq!(sides_trouble(&failed("Draft", edge)), None);
}
