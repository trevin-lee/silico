//! The triad and the view label as both apps draw them, at the viewport's bottom left: the
//! approved prototype's (docs/design/m5-ui/js/viewport.js, `drawOverlay`, "Triad, bottom left",
//! and styles.css's `.view-label`, written by interact.js's `onView`). Each app paints them, in
//! [`crate::theme`]'s colours and sizes.
//!
//! The triad is the document's X, Y, and Z as the camera sees them, each in its colour: from an
//! origin [`theme::TRIAD_INSET`] in from the canvas's left and up from its bottom, each axis
//! [`theme::TRIAD_LENGTH`] long times its part across the view, with its letter
//! [`theme::TRIAD_LABEL_PAST`] past its end. It turns with the camera, by the camera's own
//! right and up as the ViewCube does, and keeps its size whatever the zoom or the projection,
//! as the prototype's does: it's directions, not a projection of the model.
//!
//! The view label is the projection, "Orthographic" or "Perspective", and at a view the
//! prototype names, " · " and its name: "Orthographic · Iso" as a part opens at the home
//! view. A pan or a zoom keeps the name, as they keep the view's direction; an orbit drops it.
//! The views it names are the prototype's (`VP.VIEWS`): the six faces, by the ViewCube's
//! words, and its `iso`, the app's isometric view ([`navigate::ISOMETRIC`], the home view's
//! corner). The ViewCube's other seven corners, which the prototype doesn't name, nor
//! SolidWorks' standard views (*Isometric* alone among the corners), aren't named either.
//! A view is at a named one by the prototype's rule ([`navigate::at_view`]): its elevation
//! and its azimuth each within a hundredth of a radian of the view's, the top and the bottom
//! at any azimuth.

use silico_core::views::NamedView;
use silico_protocol::Camera;

use crate::navigate;
use crate::theme::{self, Rgba8};
use crate::view_cube::Offset;
use crate::words::{projection_words, view_words};

/// One of the triad's axes, as drawn, its places from the triad's origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    /// Its letter: `X`, `Y`, or `Z`.
    pub letter: &'static str,
    pub colour: Rgba8,
    /// Its end: [`theme::TRIAD_LENGTH`] times the axis's part along the view's right,
    /// rightward, and along its up, upward (the screen's y down). Zero for an axis seen end on.
    pub end: Offset,
    /// Where its letter stands: [`theme::TRIAD_LABEL_PAST`] past `end`, along the axis as
    /// drawn. The letter's middle across is here, its baseline [`theme::TRIAD_LABEL_DROP`]
    /// below.
    pub letter_at: Offset,
    /// How far it points toward the viewer: its part along the view's back, from the target
    /// toward the eye, from −1 (straight away) to 1 (straight at the viewer).
    pub toward: f64,
}

/// The triad's axes seen by `camera`, in the order they're drawn: the one pointing farthest
/// from the viewer first (the least `toward`), the nearest last, on top; those pointing as far
/// in X, Y, Z order (the prototype sorts them so, its sort stable). None for a camera that
/// makes no frame ([`Camera::frame`]).
pub fn axes(camera: &Camera) -> Option<[Axis; 3]> {
    let frame = camera.frame().ok()?;
    let length = f64::from(theme::TRIAD_LENGTH);
    let past = f64::from(theme::TRIAD_LENGTH + theme::TRIAD_LABEL_PAST);
    // An axis on the screen, a unit of the document's along it `scale` points long square
    // across the view.
    let across = |k: usize, scale: f64| {
        let mut unit = [0.0; 3];
        unit[k] = 1.0;
        navigate::screen_offset(&frame, unit, scale)
    };
    let axis = |k: usize, letter: &'static str, colour: Rgba8| Axis {
        letter,
        colour,
        end: across(k, length),
        letter_at: across(k, past),
        toward: frame.back[k],
    };
    let mut axes = [
        axis(0, "X", theme::AXIS_X),
        axis(1, "Y", theme::AXIS_Y),
        axis(2, "Z", theme::AXIS_Z),
    ];
    // Stable, as the prototype's `Array.prototype.sort`.
    axes.sort_by(|a, b| a.toward.total_cmp(&b.toward));
    Some(axes)
}

/// The views the label names, in the prototype's order (`VP.VIEWS`), which are the ones the
/// View menu's and the ViewCube's give, Ctrl+1 to Ctrl+7; and the word for its isometric view,
/// its `iso` capitalised as it writes it (`vn[0].toUpperCase() + vn.slice(1)`); the faces are
/// the ViewCube's words, "Front" to "Bottom", as the prototype's keys capitalised are.
pub const LABELLED_VIEWS: [NamedView; 7] = [
    NamedView::Front,
    NamedView::Back,
    NamedView::Left,
    NamedView::Right,
    NamedView::Top,
    NamedView::Bottom,
    navigate::ISOMETRIC,
];
const ISO: &str = "Iso";

/// The name the view label gives the view `camera` is at, if it's at one it names: the first
/// of [`LABELLED_VIEWS`] it's at ([`navigate::at_view`]; it's never within reach of two).
pub fn view_name(camera: &Camera) -> Option<String> {
    let view = LABELLED_VIEWS
        .into_iter()
        .find(|view| navigate::at_view(camera, *view))?;
    Some(if view == navigate::ISOMETRIC {
        ISO.to_owned()
    } else {
        view_words(view)
    })
}

/// The view label's words, of `camera`: the projection ("Perspective", or "Orthographic") and,
/// at a view it names ([`view_name`]), " · " and that view's name.
pub fn view_label(camera: &Camera) -> String {
    let projection = projection_words(&camera.projection);
    match view_name(camera) {
        Some(name) => format!("{projection} · {name}"),
        None => projection.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use silico_protocol::Projection;

    use super::*;

    /// Orthographic, 80 mm high, from `toward` (scaled to 100 mm out) onto the origin, `up` up.
    fn looking(toward: [f64; 3], up: [f64; 3]) -> Camera {
        Camera {
            projection: Projection::Orthographic { view_height: 80.0 },
            eye: toward.map(|c| c * 100.0),
            target: [0.0; 3],
            up,
        }
    }

    fn front() -> Camera {
        looking([0.0, -1.0, 0.0], [0.0, 0.0, 1.0])
    }

    #[test]
    fn from_the_front_the_axes_and_the_label_are_as_worked_by_hand() {
        // From −y, z up, right is z × (−y) = x: X's end 26 right and its letter 35, Z's 26 and 35
        // up (the screen's y down), Y along the view and straight away, so at the origin and
        // drawn first, X and Z after it in their order. An eye at its target makes no frame.
        let places = axes(&front()).map(|axes| axes.map(|a| (a.letter, a.end, a.letter_at)));
        assert_eq!(
            places,
            Some([
                ("Y", [0.0, 0.0], [0.0, 0.0]),
                ("X", [26.0, 0.0], [35.0, 0.0]),
                ("Z", [0.0, -26.0], [0.0, -35.0]),
            ])
        );
        assert_eq!(axes(&looking([0.0; 3], [0.0, 0.0, 1.0])), None);
        assert_eq!(view_label(&front()), "Orthographic · Front");
        let perspective = Camera {
            projection: Projection::Perspective {
                field_of_view: 30.0,
            },
            ..looking([0.0, -0.6, 0.8], [0.0, 0.8, 0.6])
        };
        assert_eq!(view_label(&perspective), "Perspective");
    }

    #[test]
    fn a_camera_that_makes_no_frame_has_no_axes_and_no_name_and_one_that_all_but_does_not_has() {
        // Its eye at its target, a NaN in it, or its up along the view: no right or up to draw by.
        // The label still says the projection.
        for camera in [
            looking([0.0; 3], [0.0, 0.0, 1.0]),
            looking([f64::NAN, -1.0, 0.0], [0.0, 0.0, 1.0]),
            looking([0.0, -1.0, 0.0], [0.0, -1.0, 0.0]),
        ] {
            assert_eq!(axes(&camera), None, "{camera:?}");
            assert_eq!(view_name(&camera), None);
            assert_eq!(view_label(&camera), "Orthographic");
        }
        // From the front, its up along the view but for 2e-9 of z, over the least a frame takes
        // (1e-9): made square to the view it's z, the front's. Of x instead, it's x: right is
        // x × (−y) = −z, so X is 26 up and Z 26 left.
        let nearly_z = looking([0.0, -1.0, 0.0], [0.0, 1.0, 2e-9]);
        assert_eq!(axes(&nearly_z), axes(&front()));
        assert_eq!(view_name(&nearly_z).as_deref(), Some("Front"));
        let nearly_x = looking([0.0, -1.0, 0.0], [2e-9, 1.0, 0.0]);
        let mut ends = axes(&nearly_x).unwrap().map(|axis| (axis.letter, axis.end));
        ends.sort_by_key(|(letter, _)| *letter);
        for ((letter, end), wanted) in
            ends.into_iter()
                .zip([[0.0, -26.0], [0.0, 0.0], [-26.0, 0.0]])
        {
            assert!(
                (0..2).all(|k| (end[k] - wanted[k]).abs() < 1e-3),
                "{letter}: {end:?}"
            );
        }
        assert_eq!(view_name(&nearly_x).as_deref(), Some("Front"));
    }

    #[test]
    fn a_view_is_named_within_a_hundredth_of_a_radian_each_way_whatever_its_up() {
        // The prototype's `viewName`: its elevation and its azimuth each within 0.01 of the named
        // view's, its up not looked at. Turned about z by 0.0099 from the front (its azimuth),
        // still Front; by 0.0101, not. Tilted up as much (its elevation), the same.
        for (angle, named) in [(0.0099f64, true), (0.0101, false)] {
            let (s, c) = (libm::sin(angle), libm::cos(angle));
            let turned = looking([s, -c, 0.0], [0.0, 0.0, 1.0]);
            let tilted = looking([0.0, -c, s], [0.0, s, c]);
            for camera in [turned, tilted] {
                assert_eq!(
                    view_name(&camera).as_deref(),
                    named.then_some("Front"),
                    "{angle}: {camera:?}"
                );
            }
        }
        // Rolled about the view, its up turned in the screen's plane by a hundredth, a quarter
        // turn (up x), or upside down (up −z): still the front.
        let r = 0.0101f64;
        for up in [
            [libm::sin(r), 0.0, libm::cos(r)],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
        ] {
            assert_eq!(
                view_name(&looking([0.0, -1.0, 0.0], up)).as_deref(),
                Some("Front"),
                "{up:?}"
            );
        }
        // Upside down from the back (+y, up −z), as an orbit over the top leaves it: Back.
        assert_eq!(
            view_name(&looking([0.0, 1.0, 0.0], [0.0, 0.0, -1.0])).as_deref(),
            Some("Back")
        );
        // Straight down or up whatever its up: Top, or Bottom.
        for up in [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.6, 0.8, 0.0]] {
            assert_eq!(
                view_name(&looking([0.0, 0.0, 1.0], up)).as_deref(),
                Some("Top")
            );
            assert_eq!(
                view_name(&looking([0.0, 0.0, -1.0], up)).as_deref(),
                Some("Bottom")
            );
        }
        // The home corner rolled a quarter turn (its up its right, (1, 1, 0)/√2): still Iso.
        let q = std::f64::consts::FRAC_1_SQRT_2;
        assert_eq!(
            view_name(&looking([1.0, -1.0, 1.0], [q, q, 0.0])).as_deref(),
            Some("Iso")
        );
    }

    #[test]
    fn a_view_is_named_by_its_elevation_and_azimuth_each_within_a_hundredth_as_the_prototype_does()
    {
        // The prototype's `viewName` holds a view by its azimuth and elevation, `dirOf(az, el) =
        // (cos el sin az, −cos el cos az, sin el)`, and names it where each is within 0.01 of the
        // named view's: a square, not a disc. So the front at az = el = 0.008 is Front, though its
        // direction is 0.0113 from the front's; and the home corner turned 0.011 in azimuth (at its
        // elevation, asin(1/√3)) isn't Iso, though its direction is only 0.011 cos(35.26°) =
        // 0.0090 from the corner's. Azimuths are compared round the circle: the back, at az = π,
        // is Back from az = −π + 0.005 as from π − 0.005.
        let dir = |az: f64, el: f64| {
            [
                libm::cos(el) * libm::sin(az),
                -libm::cos(el) * libm::cos(az),
                libm::sin(el),
            ]
        };
        let z = [0.0, 0.0, 1.0];
        assert_eq!(
            view_name(&looking(dir(0.008, 0.008), z)).as_deref(),
            Some("Front")
        );
        let iso_el = libm::asin(1.0 / 3f64.sqrt());
        assert_eq!(
            view_name(&looking(
                dir(std::f64::consts::FRAC_PI_4 + 0.011, iso_el),
                z
            )),
            None
        );
        assert_eq!(
            view_name(&looking(
                dir(std::f64::consts::FRAC_PI_4 + 0.009, iso_el),
                z
            ))
            .as_deref(),
            Some("Iso")
        );
        let pi = std::f64::consts::PI;
        for az in [-pi + 0.005, pi - 0.005] {
            assert_eq!(
                view_name(&looking(dir(az, 0.0), z)).as_deref(),
                Some("Back"),
                "{az}"
            );
        }
    }

    #[test]
    fn near_the_top_or_the_bottom_any_azimuth_is_the_top_or_the_bottom() {
        // The prototype's `Math.abs(v.el) > 1.5`: the top and the bottom (±π/2) take any azimuth.
        // From π/2 − 0.005 at azimuths 1.0 and −2.5, far from the top's own (π, its direction's
        // `atan2(0, −0)`: 2.14 and 0.64 away round the circle), only that clause names it: Top;
        // as far below the bottom's, Bottom. At 0.011 off the pole, neither: no other named view
        // is within a hundredth there.
        let dir = |az: f64, el: f64| {
            [
                libm::cos(el) * libm::sin(az),
                -libm::cos(el) * libm::cos(az),
                libm::sin(el),
            ]
        };
        let half = std::f64::consts::FRAC_PI_2;
        let z = [0.0, 0.0, 1.0];
        let y = [0.0, 1.0, 0.0];
        for az in [1.0, -2.5] {
            assert_eq!(
                view_name(&looking(dir(az, half - 0.005), z)).as_deref(),
                Some("Top"),
                "{az}"
            );
            assert_eq!(
                view_name(&looking(dir(az, -half + 0.005), y)).as_deref(),
                Some("Bottom"),
                "{az}"
            );
            assert_eq!(view_name(&looking(dir(az, half - 0.011), z)), None, "{az}");
            assert_eq!(view_name(&looking(dir(az, -half + 0.011), y)), None, "{az}");
        }
    }

    #[test]
    fn a_view_exactly_a_hundredth_off_in_elevation_is_not_named() {
        // The prototype's `<`, not `≤`: this eye's direction has z = 0.009999833334166664 (bits
        // 0x3f847acae915e807, whose `asin` is 0.01 exactly), so it's 0.01 above the front, to
        // the bit: not Front.
        let camera = looking(
            [0.0, -0.9999500004166653, 0.009999833334166664],
            [0.0, 0.0, 1.0],
        );
        let back = camera.frame().unwrap().back;
        assert_eq!(back[2].to_bits(), 0x3f84_7aca_e915_e807);
        assert_eq!(libm::asin(back[2]), 0.01);
        assert_eq!(view_name(&camera), None);
    }

    #[test]
    fn a_view_a_hair_inside_or_outside_a_hundredth_in_azimuth_is_named_by_the_prototypes_sum() {
        // At the azimuth's edge the name turns on the last bits of the prototype's sum as it's
        // written, `((az − v.az + π) % 2π + 2π) % 2π − π`, the azimuth `atan2(x, −y)` (the
        // inverse of `dirOf`). These eyes, on the horizon by a side view or the back, are 0.01 in
        // azimuth from it to within 2.2e-16 or 1.6e-15, on one side or the other: each turn worked
        // here by that sum, and each name as it gives.
        use std::f64::consts::{PI, TAU};
        let turn = |eye: [f64; 3], view_azimuth: f64| {
            let azimuth = libm::atan2(eye[0], -eye[1]);
            (((azimuth - view_azimuth + PI) % TAU + TAU) % TAU - PI).abs()
        };
        for (eye, view_azimuth, name) in [
            (
                [0.9999833334167019, 99.99500004166653, 0.0],
                PI,
                Some("Back"),
            ),
            (
                [-99.99500004166653, -0.9999833334166958, 0.0],
                -PI / 2.0,
                Some("Left"),
            ),
            (
                [99.99500004166653, -0.9999833334166958, 0.0],
                PI / 2.0,
                Some("Right"),
            ),
            (
                [-99.99500004166653, 0.9999833334167056, 0.0],
                -PI / 2.0,
                None,
            ),
        ] {
            let camera = Camera {
                eye,
                ..looking([0.0, -1.0, 0.0], [0.0, 0.0, 1.0])
            };
            let turned = turn(camera.frame().unwrap().back, view_azimuth);
            assert!(
                (turned - 0.01).abs() < 2e-15 && (turned < 0.01) == name.is_some(),
                "{eye:?}: {turned:e}"
            );
            assert_eq!(view_name(&camera).as_deref(), name, "{eye:?}");
        }
    }

    #[test]
    fn an_orbit_of_a_point_keeps_the_name_and_of_two_drops_it() {
        // Half a degree a point (`navigate::ORBIT_DEGREES_PER_POINT`): one point turns the view
        // 0.5° = 0.008727 rad, inside a hundredth; two turn it 1° = 0.017453, outside.
        let one = crate::navigate::orbit(&front(), 1.0, 0.0).unwrap();
        let two = crate::navigate::orbit(&front(), 2.0, 0.0).unwrap();
        assert_eq!(view_name(&one).as_deref(), Some("Front"));
        assert_eq!(view_name(&two), None);
        let up_two = crate::navigate::orbit(&front(), 0.0, 2.0).unwrap();
        assert_eq!(view_name(&up_two), None);
    }
}
