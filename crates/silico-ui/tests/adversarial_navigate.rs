//! Hostile input for the camera's arithmetic, which both apps' viewports move by (M5.6): the
//! controls given non-finite, degenerate, and extreme numbers. Expected values by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use silico_protocol::{Camera, Projection};
use silico_ui::navigate;

fn distance(camera: &Camera) -> f64 {
    let d = [
        camera.eye[0] - camera.target[0],
        camera.eye[1] - camera.target[1],
        camera.eye[2] - camera.target[2],
    ];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

fn front(view_height: f64) -> Camera {
    Camera {
        projection: Projection::Orthographic { view_height },
        eye: [0.0, -100.0, 0.0],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    }
}

fn perspective(distance: f64) -> Camera {
    Camera {
        projection: Projection::Perspective {
            field_of_view: 30.0,
        },
        eye: [0.0, -distance, 0.0],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    }
}

#[test]
fn non_finite_drags_wheels_and_cursors_leave_the_view_as_it_was() {
    for camera in [front(80.0), perspective(100.0)] {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(navigate::orbit(&camera, bad, 0.0), None, "{bad}");
            assert_eq!(navigate::orbit(&camera, 0.0, bad), None, "{bad}");
            assert_eq!(navigate::pan(&camera, bad, 0.0, 400.0), None, "{bad}");
            assert_eq!(navigate::pan(&camera, 0.0, bad, 400.0), None, "{bad}");
            assert_eq!(navigate::zoom(&camera, bad, [0.0, 0.0], 400.0), None);
            assert_eq!(navigate::zoom(&camera, 200.0, [bad, 0.0], 400.0), None);
            assert_eq!(navigate::pan(&camera, 1.0, 1.0, bad), None);
            assert_eq!(navigate::zoom(&camera, 200.0, [0.0, 0.0], bad), None);
        }
    }
}

#[test]
fn a_viewport_of_no_height_pans_and_zooms_nothing_and_fits_nothing_wrong() {
    // No points high: no scale to pan or zoom by. A fit to a viewport of no width or height
    // is refused or a camera that passes its check, never a NaN one.
    let camera = front(80.0);
    for height in [0.0, -1.0] {
        assert_eq!(navigate::pan(&camera, 10.0, 10.0, height), None);
        assert_eq!(navigate::zoom(&camera, 200.0, [5.0, 5.0], height), None);
    }
    let cube = [[0.0; 3], [20.0; 3]];
    for (width, height) in [(0, 0), (0, 400), (400, 0), (1, 1), (1, 4096), (4096, 1)] {
        if let Some(fitted) = navigate::fit(&camera, cube, width, height) {
            assert!(
                fitted.check(width.max(1), height.max(1)).is_ok(),
                "{width} by {height}"
            );
        }
        let named = navigate::named(navigate::HOME, cube, width, height).unwrap();
        assert!(
            named.check(width.max(1), height.max(1)).is_ok(),
            "{width} by {height}"
        );
    }
    // One pixel high, one point a pixel: a pan of a point moves the whole view's height.
    let panned = navigate::pan(&camera, 0.0, 1.0, 1.0).unwrap();
    assert_eq!(panned.target, [0.0, 0.0, 80.0]);
}

#[test]
fn zooming_in_and_out_without_end_stops_at_what_a_renderer_draws() {
    // 80 mm halved at each step stops once a halving would pass 1e-6 mm, and doubled stops
    // once one would pass 1e12 mm; perspective, once the eye would come within 1e-6 mm of
    // the target, or go past 1e12 mm. Every camera on the way passes its check.
    for start in [front(80.0), perspective(100.0)] {
        for scroll in [200.0, -200.0] {
            let mut camera = start.clone();
            let mut steps = 0;
            while let Some(next) = navigate::zoom(&camera, scroll, [37.0, -11.0], 400.0) {
                assert!(next.frame().is_ok());
                camera = next;
                steps += 1;
                assert!(steps < 200, "zoomed {steps} times without stopping");
            }
            match camera.projection {
                Projection::Orthographic { view_height } if scroll > 0.0 => {
                    // 80 · 2⁻²⁶ is the last halving at or over 1e-6.
                    assert_eq!(steps, 26);
                    assert_eq!(view_height, 80.0 / 67_108_864.0);
                }
                Projection::Orthographic { view_height } => {
                    assert!(view_height <= 1e12 && view_height * 2.0 > 1e12);
                }
                Projection::Perspective { .. } if scroll > 0.0 => {
                    assert!(distance(&camera) >= 1e-6 && distance(&camera) / 2.0 < 1e-6);
                }
                Projection::Perspective { .. } => {
                    assert!(camera.eye.iter().all(|c| c.abs() <= 1e12));
                }
            }
        }
    }
}

#[test]
fn an_orbit_over_the_poles_and_round_comes_back_where_it_began() {
    // 720 drags of a point down: a whole turn about the view's right, over the top and
    // under the bottom. Each step passes its check, keeps the eye's distance, and keeps the
    // up across the view; the last is the first, to 1e-9 of the distance.
    for start in [front(80.0), perspective(100.0)] {
        let mut camera = start.clone();
        for step in 0..720 {
            camera = navigate::orbit(&camera, 0.0, 1.0).unwrap();
            let frame = camera.frame().unwrap();
            assert!((distance(&camera) - 100.0).abs() < 1e-9, "step {step}");
            let along = frame.up[0] * frame.back[0]
                + frame.up[1] * frame.back[1]
                + frame.up[2] * frame.back[2];
            assert!(along.abs() < 1e-12, "step {step}");
        }
        for k in 0..3 {
            assert!(
                (camera.eye[k] - start.eye[k]).abs() < 1e-9 * 100.0,
                "{camera:?}"
            );
            assert!((camera.up[k] - start.up[k]).abs() < 1e-9, "{camera:?}");
        }
        // Straight down onto the target: one quarter turn up from the front, 180 points.
        let over = navigate::orbit(&start, 0.0, 180.0).unwrap();
        assert!(over.frame().is_ok());
        assert!((over.eye[2] - 100.0).abs() < 1e-12 && over.eye[0].abs() < 1e-12);
        // Turned about z there, the view spins about its own axis, still valid.
        let spun = navigate::orbit(&over, 90.0, 0.0).unwrap();
        assert!(spun.frame().is_ok());
        assert!((spun.eye[2] - 100.0).abs() < 1e-12);
    }
}

#[test]
fn a_pan_a_metre_out_and_back_comes_back_to_a_micrometre() {
    // 1e6 mm out on every axis, 0.2 mm a point: 1,000 pans of a point each way, and a turn
    // and back, leave the target within 1e-6 mm of where it was.
    let far = Camera {
        projection: Projection::Orthographic { view_height: 80.0 },
        eye: [1e6, 1e6 - 100.0, 1e6],
        target: [1e6; 3],
        up: [0.0, 0.0, 1.0],
    };
    let mut camera = far.clone();
    for _ in 0..1000 {
        camera = navigate::pan(&camera, 1.0, -1.0, 400.0).unwrap();
    }
    assert!((camera.target[0] - (1e6 - 200.0)).abs() < 1e-6);
    assert!((camera.target[2] - (1e6 - 200.0)).abs() < 1e-6);
    for _ in 0..1000 {
        camera = navigate::pan(&camera, -1.0, 1.0, 400.0).unwrap();
    }
    for k in 0..3 {
        assert!(
            (camera.target[k] - far.target[k]).abs() < 1e-6,
            "{camera:?}"
        );
        assert!((camera.eye[k] - far.eye[k]).abs() < 1e-6, "{camera:?}");
    }
}

#[test]
fn a_perspective_eye_a_micrometre_from_its_target_still_pans_orbits_and_zooms_out() {
    // 4e-6 mm away: a halving is taken, a second (1e-6, at the least) too, a third refused;
    // a pan and an orbit there keep a valid camera; zooming out again works.
    let near = perspective(4e-6);
    let once = navigate::zoom(&near, 200.0, [0.0, 0.0], 400.0).unwrap();
    assert!((distance(&once) - 2e-6).abs() < 1e-18);
    let twice = navigate::zoom(&once, 200.0, [0.0, 0.0], 400.0).unwrap();
    assert!(navigate::zoom(&twice, 200.0, [0.0, 0.0], 400.0).is_none());
    assert!(
        navigate::pan(&twice, 50.0, 50.0, 400.0)
            .unwrap()
            .frame()
            .is_ok()
    );
    assert!(navigate::orbit(&twice, 50.0, 50.0).unwrap().frame().is_ok());
    let out = navigate::zoom(&twice, -800.0, [0.0, 0.0], 400.0).unwrap();
    assert!((distance(&out) - 1.6e-5).abs() < 1e-17);
}
