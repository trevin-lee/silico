//! The viewport's camera controls both apps share (docs/design/m5.0-app.md, section 8,
//! *Navigation*; docs/ux/fusion.md, *Navigation defaults*): orbit about the target, pan, and
//! zoom toward the cursor, on the core's [`Camera`] in `f64`. The egui app's `navigate`
//! re-exports them beside its fits and named views, and the GPUI app reads them here
//! (docs/design/gpui-port.md, section 3, *Input*). Each gives the camera it makes, or none when that
//! camera makes no frame ([`Camera::frame`]), so the view stays as it was.

use silico_protocol::vec3::{cross, dot, sub};
use silico_protocol::{Camera, Projection};

/// How far a drag of one point orbits, in degrees: half a turn across 360 points.
pub const ORBIT_DEGREES_PER_POINT: f64 = 0.5;

/// How far the wheel scrolls, in points, to halve (or double) the view's size.
pub const ZOOM_POINTS_PER_OCTAVE: f64 = 200.0;

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scaled(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

/// `v` turned by `angle` radians about the unit `axis` (Rodrigues' formula).
fn rotated(v: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let (sin, cos) = (libm::sin(angle), libm::cos(angle));
    let along = dot(axis, v) * (1.0 - cos);
    add(
        add(scaled(v, cos), scaled(cross(axis, v), sin)),
        scaled(axis, along),
    )
}

/// `camera` if it makes a frame ([`Camera::frame`]).
fn checked(camera: Camera) -> Option<Camera> {
    camera.frame().ok().map(|_| camera)
}

/// How many mm a point spans at the target's depth, in a view `height` points high: what a
/// pan moves the view by for each point dragged.
pub fn mm_per_point(camera: &Camera, height: f64) -> Option<f64> {
    let frame = camera.frame().ok()?;
    let view_height = match camera.projection {
        Projection::Orthographic { view_height } => view_height,
        Projection::Perspective { field_of_view } => {
            2.0 * frame.distance * libm::tan(field_of_view.to_radians() / 2.0)
        }
    };
    (height > 0.0 && height.is_finite()).then(|| view_height / height)
}

/// Orbits about the target by a drag of `dx`, `dy` points (y down, as the screen's), as
/// Fusion's constrained orbit turns a Z-up model: across, about the world's Z through the
/// target; up and down, about the view's right. The model turns with the pointer: a drag to
/// the right brings its left side into view, and a drag up its bottom.
pub fn orbit(camera: &Camera, dx: f64, dy: f64) -> Option<Camera> {
    let frame = camera.frame().ok()?;
    let per_point = ORBIT_DEGREES_PER_POINT.to_radians();
    let turn = |v: [f64; 3]| {
        let tilted = rotated(v, frame.right, -dy * per_point);
        rotated(tilted, [0.0, 0.0, 1.0], -dx * per_point)
    };
    let offset = turn(sub(camera.eye, camera.target));
    checked(Camera {
        eye: add(camera.target, offset),
        up: turn(frame.up),
        ..*camera
    })
}

/// Pans by a drag of `dx`, `dy` points (y down) in a view `height` points high: the model
/// follows the pointer at the target's depth.
pub fn pan(camera: &Camera, dx: f64, dy: f64, height: f64) -> Option<Camera> {
    let frame = camera.frame().ok()?;
    let mm = mm_per_point(camera, height)?;
    let shift = add(scaled(frame.right, -dx * mm), scaled(frame.up, dy * mm));
    checked(Camera {
        eye: add(camera.eye, shift),
        target: add(camera.target, shift),
        ..*camera
    })
}

/// Zooms by `scroll` points of the wheel (positive toward the model: in) toward the point
/// under the cursor, `cursor` points from the view's centre (y down), in a view `height`
/// points high: that point, at the target's depth, stays under the cursor (#196's M5.6;
/// docs/design/m5.0-app.md, section 8). The view's size scales by 2^(−scroll / 200).
pub fn zoom(camera: &Camera, scroll: f64, cursor: [f64; 2], height: f64) -> Option<Camera> {
    let frame = camera.frame().ok()?;
    let mm = mm_per_point(camera, height)?;
    let factor = libm::exp2(-scroll / ZOOM_POINTS_PER_OCTAVE);
    let under = add(
        camera.target,
        add(
            scaled(frame.right, cursor[0] * mm),
            scaled(frame.up, -cursor[1] * mm),
        ),
    );
    let about = |p: [f64; 3]| add(under, scaled(sub(p, under), factor));
    let target = about(camera.target);
    let (eye, projection) = match camera.projection {
        Projection::Orthographic { view_height } => (
            add(camera.eye, sub(target, camera.target)),
            Projection::Orthographic {
                view_height: view_height * factor,
            },
        ),
        Projection::Perspective { .. } => (about(camera.eye), camera.projection),
    };
    checked(Camera {
        projection,
        eye,
        target,
        up: camera.up,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top() -> Camera {
        Camera {
            projection: Projection::Orthographic { view_height: 100.0 },
            eye: [0.0, 0.0, 100.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
        }
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    #[test]
    fn a_drag_of_180_points_across_turns_the_view_a_quarter_about_z() {
        // From the top, its up +y: a quarter turn about z by −90° takes +y to +x.
        let turned = orbit(&top(), 180.0, 0.0).unwrap();
        assert!(close(turned.eye, [0.0, 0.0, 100.0]));
        assert!(close(turned.up, [1.0, 0.0, 0.0]), "{:?}", turned.up);
    }

    #[test]
    fn a_pan_moves_the_view_by_the_points_dragged_at_its_scale() {
        // 100 mm over 200 points: half a mm a point. A drag right by 20 moves the view
        // left by 10 mm, the model following the pointer; one down by 10, up by 5.
        let panned = pan(&top(), 20.0, 10.0, 200.0).unwrap();
        assert!(
            close(panned.target, [-10.0, 5.0, 0.0]),
            "{:?}",
            panned.target
        );
        assert!(close(panned.eye, [-10.0, 5.0, 100.0]));
    }

    #[test]
    fn two_hundred_points_of_scroll_halve_the_view_about_the_cursor() {
        // The cursor 40 points right of centre, at half a mm a point: (20, 0) stays put.
        let zoomed = zoom(&top(), 200.0, [40.0, 0.0], 200.0).unwrap();
        assert_eq!(
            zoomed.projection,
            Projection::Orthographic { view_height: 50.0 }
        );
        assert!(
            close(zoomed.target, [10.0, 0.0, 0.0]),
            "{:?}",
            zoomed.target
        );
    }

    #[test]
    fn a_camera_that_makes_no_frame_is_refused() {
        assert_eq!(zoom(&top(), f64::NAN, [0.0, 0.0], 200.0), None);
        assert_eq!(pan(&top(), 1.0, 1.0, 0.0), None);
    }
}
