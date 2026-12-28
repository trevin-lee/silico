//! A viewport's camera moved by its controls, worked by hand on one box, 40 × 20 × 10 mm at the
//! origin, in a pane 800 × 540 pixels. A view fitted to it is onto its centre, (20, 10, 5), from
//! its diagonal, √(40² + 20² + 10²) = √2100 mm, away, and 1.1 times as high as the larger of its
//! extent up the image and its extent across it times 540 / 800: 1.1 · max(10, 27) = 29.7 mm
//! from the front, 1.1 · max(10, 13.5) = 14.85 from the right.

use silico_core::views::NamedView;
use silico_protocol::{Camera, Mesh, Projection};

use super::{ViewAsk, ViewCamera, extent};
use crate::navigate::{self, Framing, Inset, Navigation};
use crate::transition::Motion;

const BLOCK: [[f64; 3]; 2] = [[0.0; 3], [40.0, 20.0, 10.0]];
const CENTRE: [f64; 3] = [20.0, 10.0, 5.0];
const PANE: [u32; 2] = [800, 540];
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// The block's diagonal, √2100.
fn diagonal() -> f64 {
    2100f64.sqrt()
}

#[track_caller]
fn near(a: [f64; 3], b: [f64; 3], within: f64) {
    for k in 0..3 {
        assert!((a[k] - b[k]).abs() <= within, "{a:?} against {b:?}");
    }
}

#[track_caller]
fn high(camera: &Camera, height: f64) {
    let Projection::Orthographic { view_height } = camera.projection else {
        panic!("{camera:?} isn't orthographic")
    };
    assert!(
        (view_height - height).abs() < 1e-9,
        "{view_height} against {height}"
    );
}

/// `camera` looking onto `target` from `toward`, a unit vector, the block's diagonal away.
#[track_caller]
fn from(camera: &Camera, target: [f64; 3], toward: [f64; 3]) {
    near(camera.target, target, 1e-9);
    let eye = std::array::from_fn(|k| target[k] + toward[k] * diagonal());
    near(camera.eye, eye, 1e-9);
}

/// The front view of the block, as a first read gives it.
fn front() -> Camera {
    Camera {
        projection: Projection::Orthographic { view_height: 29.7 },
        eye: [20.0, 10.0 - diagonal(), 5.0],
        target: CENTRE,
        up: UP,
    }
}

/// The block's view, placed at its front in the pane.
fn placed() -> ViewCamera {
    let mut view = ViewCamera::default();
    view.sized(PANE[1], &[BLOCK]);
    view.place(Some(front()));
    view
}

/// `view` given what it was asked, of the block alone, 200 ms from `now`.
fn give(view: &mut ViewCamera, now: f64) {
    let motion = Motion { now, seconds: 0.2 };
    view.give_asked(Some(BLOCK), &[BLOCK], PANE, motion);
    assert!(!view.asked());
}

#[test]
fn the_first_reads_camera_is_taken_once_and_never_over_one_chosen() {
    let mut view = ViewCamera::default();
    assert!(!view.placed());
    // A read that gives none (a part with nothing to fit) places the stand-in: the isometric
    // view of a 100 mm cube about the origin.
    let stand_in = view.camera().clone();
    near(stand_in.target, [0.0; 3], 0.0);
    view.place(None);
    assert!(view.placed());
    assert_eq!(view.camera(), &stand_in);
    view.place(Some(front()));
    assert_eq!(view.camera(), &stand_in);
    // Not placed, a read's is taken; and one the person moved to isn't replaced.
    let mut view = placed();
    assert_eq!(view.camera(), &front());
    let panned = navigate::pan(view.camera(), 10.0, 0.0, 540.0);
    assert!(view.moved(panned.clone(), &[BLOCK]));
    view.place(Some(front()));
    assert_eq!(Some(view.camera().clone()), panned);
}

#[test]
fn a_view_asked_for_waits_for_the_panes_size_then_eases_there_and_ends_on_it_exactly() {
    let mut view = placed();
    view.ask(ViewAsk::Named(NamedView::Right));
    assert!(view.asked());
    assert_eq!(view.camera(), &front());
    assert!(view.transition().is_none());
    // Given at 5 s: still at the front, heading for the right, and nothing left asked.
    give(&mut view, 5.0);
    assert_eq!(view.camera(), &front());
    let right = view.heading().clone();
    from(&right, CENTRE, [1.0, 0.0, 0.0]);
    near(right.up, UP, 0.0);
    high(&right, 14.85);
    give(&mut view, 5.0);
    assert_eq!(view.heading(), &right);
    // 50 ms on, 2 · ¼² = ⅛ of the way: 11.25° round, and the height 29.7 − 14.85 / 8.
    view.advance(5.05, false, &[BLOCK]);
    let a = 11.25f64.to_radians();
    from(view.camera(), CENTRE, [libm::sin(a), -libm::cos(a), 0.0]);
    high(view.camera(), 27.843_75);
    assert_eq!(view.labelled(), &front());
    // 100 ms, half: 45°, and halfway between the heights.
    view.advance(5.1, false, &[BLOCK]);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    from(view.camera(), CENTRE, [s, -s, 0.0]);
    high(view.camera(), 22.275);
    assert!(view.transition().is_some());
    // 200 ms: there, to the bit, and still there after.
    view.advance(5.2 + 1e-9, false, &[BLOCK]);
    assert!(view.transition().is_none());
    assert_eq!(view.camera(), &right);
    assert_eq!(view.labelled(), &right);
    view.advance(9.0, false, &[BLOCK]);
    assert_eq!(view.camera(), &right);
    // Asked where it is, there's nothing to ease.
    view.ask(ViewAsk::Named(NamedView::Right));
    give(&mut view, 9.0);
    assert!(view.transition().is_none());
    assert_eq!(view.camera(), &right);
}

#[test]
fn with_no_time_to_take_a_view_asked_for_is_there_at_once() {
    let mut view = placed();
    view.ask(ViewAsk::Named(NamedView::Top));
    view.give_asked(Some(BLOCK), &[BLOCK], PANE, Motion::JUMP);
    assert!(view.transition().is_none());
    from(view.camera(), CENTRE, UP);
    near(view.camera().up, [0.0, 1.0, 0.0], 0.0);
    high(view.camera(), 29.7);
}

#[test]
fn a_press_mid_transition_leaves_the_view_as_last_drawn_and_one_after_it_is_on_the_view_asked() {
    let mut view = placed();
    view.ask(ViewAsk::Named(NamedView::Right));
    give(&mut view, 0.0);
    view.advance(0.1, false, &[BLOCK]);
    let drawn = view.camera().clone();
    view.advance(0.15, true, &[BLOCK]);
    assert!(view.transition().is_none());
    assert_eq!(view.camera(), &drawn);
    // From there to the front again, pressed only once its 200 ms are up.
    view.ask(ViewAsk::Named(NamedView::Front));
    give(&mut view, 1.0);
    let front = view.heading().clone();
    view.advance(1.1, false, &[BLOCK]);
    view.advance(1.3, true, &[BLOCK]);
    assert!(view.transition().is_none());
    assert_eq!(view.camera(), &front);
}

#[test]
fn a_step_mid_transition_goes_on_from_where_the_view_had_reached() {
    // Halfway from the front to the right, then an orbit of 90 points: 45° more the other way
    // round (the model turned with the pointer), the front again but for its height.
    let mut view = placed();
    view.ask(ViewAsk::Named(NamedView::Right));
    give(&mut view, 0.0);
    view.advance(0.1, false, &[BLOCK]);
    let turned = navigate::orbit(view.camera(), 90.0, 0.0);
    assert!(view.moved(turned, &[BLOCK]));
    assert!(view.transition().is_none());
    from(view.camera(), CENTRE, [0.0, -1.0, 0.0]);
    high(view.camera(), 22.275);
    // A step that makes no camera moves nothing, and ends no transition.
    view.ask(ViewAsk::Named(NamedView::Right));
    give(&mut view, 1.0);
    assert!(!view.moved(None, &[BLOCK]));
    assert!(view.transition().is_some());
}

#[test]
fn a_view_asked_for_mid_transition_starts_from_there_its_label_the_first_ones() {
    let mut view = placed();
    view.ask(ViewAsk::Named(NamedView::Right));
    give(&mut view, 0.0);
    view.advance(0.1, false, &[BLOCK]);
    let reached = view.camera().clone();
    view.ask(ViewAsk::Named(NamedView::Front));
    give(&mut view, 0.1);
    assert_eq!(view.camera(), &reached);
    assert_eq!(view.labelled(), &front());
    // Half the way back: 45° / 2 from the front.
    view.advance(0.2, false, &[BLOCK]);
    let a = 22.5f64.to_radians();
    from(view.camera(), CENTRE, [libm::sin(a), -libm::cos(a), 0.0]);
    // The last of two asked before either is given is the one given.
    view.ask(ViewAsk::Named(NamedView::Top));
    view.ask(ViewAsk::Named(NamedView::Bottom));
    give(&mut view, 0.3);
    from(view.heading(), CENTRE, [0.0, 0.0, -1.0]);
}

#[test]
fn fit_keeps_the_way_it_looks_and_with_nothing_to_fit_the_view_stays() {
    let mut view = placed();
    let away = navigate::pan(view.camera(), 300.0, 120.0, 540.0);
    view.moved(away, &[BLOCK]);
    let far = navigate::zoom(view.camera(), -400.0, [0.0, 0.0], 540.0);
    view.moved(far, &[BLOCK]);
    let before = view.camera().clone();
    // Nothing shown, or a point alone, which has no extent.
    for nothing in [None, Some([CENTRE, CENTRE])] {
        view.ask(ViewAsk::Fit);
        view.give_asked(nothing, &[BLOCK], PANE, Motion::JUMP);
        assert_eq!(view.camera(), &before);
    }
    view.ask(ViewAsk::Fit);
    view.give_asked(Some(BLOCK), &[BLOCK], PANE, Motion::JUMP);
    from(view.camera(), CENTRE, [0.0, -1.0, 0.0]);
    high(view.camera(), 29.7);
}

#[test]
fn a_named_view_and_look_at_with_nothing_to_fit_are_the_cubes() {
    // The 100 mm cube about the origin: 1.1 · 100 = 110 mm high (67.5 across), √30000 away.
    for nothing in [None, Some([CENTRE, CENTRE])] {
        for ask in [
            ViewAsk::Named(NamedView::Back),
            ViewAsk::face([0.0, 1.0, 0.0]),
        ] {
            let mut view = placed();
            view.ask(ask);
            view.give_asked(nothing, &[], PANE, Motion::JUMP);
            near(view.camera().target, [0.0; 3], 0.0);
            near(view.camera().eye, [0.0, 30_000f64.sqrt(), 0.0], 1e-9);
            near(view.camera().up, UP, 0.0);
            high(view.camera(), 110.0);
        }
    }
}

#[test]
fn look_at_a_face_is_from_its_normal_with_z_up_or_y_for_a_face_that_looks_along_z() {
    // A face sloped between front and top, its normal (0, −1, 1)/√2: z square to it up, (0, 1,
    // 1)/√2. Up the image the block is (20 + 10)/√2 = 21.2 mm, less than its 27 across.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let mut view = placed();
    view.ask(ViewAsk::face([0.0, -s, s]));
    view.give_asked(Some(BLOCK), &[BLOCK], PANE, Motion::JUMP);
    from(view.camera(), CENTRE, [0.0, -s, s]);
    near(view.camera().up, [0.0, s, s], 1e-15);
    high(view.camera(), 29.7);
    view.ask(ViewAsk::face([0.0, 0.0, -1.0]));
    view.give_asked(Some(BLOCK), &[BLOCK], PANE, Motion::JUMP);
    from(view.camera(), CENTRE, [0.0, 0.0, -1.0]);
    near(view.camera().up, [0.0, 1.0, 0.0], 0.0);
}

#[test]
fn a_sketch_open_is_fitted_with_what_the_pane_shows_clear_of_its_bands() {
    // A sketch from (40, 0, 0) to (80, 0, 10) with the block: 80 × 20 × 10, centred on (40, 10,
    // 5). With the right 400 pixels covered, 400 × 540 left: from the front 80 · 540 / 400 =
    // 108 · 1.1 = 118.8 mm over 540 pixels, 0.22 mm each, and the pane's centre 200 pixels, 44
    // mm, right of the box's.
    let mut view = placed();
    view.frame_with(Framing {
        sketch_box: Some([[40.0, 0.0, 0.0], [80.0, 0.0, 10.0]]),
        inset: Inset {
            right: 400,
            ..Inset::default()
        },
    });
    view.ask(ViewAsk::Fit);
    view.give_asked(Some(BLOCK), &[BLOCK], PANE, Motion::JUMP);
    near(view.camera().target, [84.0, 10.0, 5.0], 1e-9);
    high(view.camera(), 118.8);
    // The sketch alone, nothing else shown.
    view.frame_with(Framing {
        sketch_box: Some([[40.0, 0.0, 0.0], [80.0, 0.0, 10.0]]),
        ..Framing::default()
    });
    view.ask(ViewAsk::Fit);
    view.give_asked(None, &[], PANE, Motion::JUMP);
    near(view.camera().target, [60.0, 0.0, 5.0], 1e-9);
}

#[test]
fn a_view_is_raised_to_the_least_the_bodies_drawn_allow_as_the_pane_or_they_change() {
    // Onto the block's centre, its reach is half its diagonal: at 540 rows the least is 540 ·
    // ½√2100 / 2¹⁹ · 1.01 mm; at 1,080, twice it.
    let least = 540.0 * diagonal() / 2.0 / 524_288.0 * 1.01;
    let tiny = Camera {
        projection: Projection::Orthographic { view_height: 1e-5 },
        ..front()
    };
    let raised = |view: &ViewCamera, height: f64| {
        let Projection::Orthographic { view_height } = view.camera().projection else {
            panic!("orthographic")
        };
        assert!(
            (view_height - height).abs() < 1e-15,
            "{view_height} {height}"
        );
    };
    let mut view = placed();
    assert_eq!(view.rows(), 540);
    view.set(tiny.clone());
    raised(&view, 1e-5);
    // The same pane changes nothing; what's drawn does; a taller pane does.
    view.sized(540, &[BLOCK]);
    raised(&view, 1e-5);
    view.clamp(&[BLOCK]);
    raised(&view, least);
    view.sized(1080, &[BLOCK]);
    raised(&view, 2.0 * least);
    // No rows is one.
    view.sized(0, &[BLOCK]);
    assert_eq!(view.rows(), 1);
    // Moved under it, and zoomed into: it stops there, wherever the pointer is.
    let mut view = placed();
    assert!(view.moved(Some(tiny), &[BLOCK]));
    raised(&view, least);
    let target = view.camera().target;
    view.zoom(200.0, [100.0, -50.0], 540.0, &[BLOCK]);
    raised(&view, least);
    near(view.camera().target, target, 1e-12);
    // Out again, 200 points double it; and nothing drawn has no least.
    assert!(view.zoom(-200.0, [0.0, 0.0], 540.0, &[BLOCK]));
    raised(&view, 2.0 * least);
    // With room to zoom in, a turn that's no number goes nowhere.
    assert!(!view.zoom(f64::NAN, [0.0, 0.0], 540.0, &[BLOCK]));
    raised(&view, 2.0 * least);
    assert!(view.zoom(400.0, [0.0, 0.0], 540.0, &[]));
    raised(&view, least / 2.0);
    assert!(!view.zoom(0.0, [0.0, 0.0], 540.0, &[BLOCK]));
}

#[test]
fn a_view_is_raised_for_the_pane_its_given_in_the_first_ones_too() {
    // Fitted to the block, 29.7 mm, while something 1e6 mm out is drawn: the least in 540 rows is
    // 540 · 1e6 / 2¹⁹ · 1.01 = 1,040.3 mm, in a camera's first view as in any.
    let far = [[0.0; 3], [1e6, 0.0, 0.0]];
    let mut view = ViewCamera::default();
    view.give(
        ViewAsk::Named(NamedView::Front),
        Some(BLOCK),
        &[far],
        PANE,
        Motion::JUMP,
    );
    assert_eq!(view.rows(), 540);
    let Projection::Orthographic { view_height } = view.camera().projection else {
        panic!("orthographic")
    };
    assert!((view_height - 1040.268).abs() < 0.1, "{view_height}");
    // With nothing asked, a pane twice as high still raises it to twice that.
    view.give_asked(None, &[far], [800, 1080], Motion::JUMP);
    let Projection::Orthographic { view_height } = view.camera().projection else {
        panic!("orthographic")
    };
    assert!((view_height - 2080.536).abs() < 0.2, "{view_height}");
}

#[test]
fn a_transition_to_a_view_the_bodies_no_longer_allow_is_raised_as_it_goes() {
    // Eased to a fit of a box 1e-4 mm across, while a body 1e6 mm out comes to be drawn: its
    // least, 540 · 1e6 / 2¹⁹ · 1.01 = 1,040.3 mm, is what each step is raised to.
    let mut view = placed();
    let small = [[0.0; 3], [1e-4; 3]];
    view.ask(ViewAsk::Fit);
    view.give_asked(
        Some(small),
        &[small],
        PANE,
        Motion {
            now: 0.0,
            seconds: 0.2,
        },
    );
    let far = [[0.0; 3], [1e6, 0.0, 0.0]];
    for now in [0.1, 0.3] {
        view.advance(now, false, &[far]);
        let Projection::Orthographic { view_height } = view.camera().projection else {
            panic!("orthographic")
        };
        assert!((view_height - 1040.268).abs() < 0.1, "{view_height}");
    }
    assert!(view.transition().is_none());
}

#[test]
fn a_projection_chosen_ends_a_transition_on_its_view_and_is_kept_by_the_views_after() {
    let mut view = placed();
    assert!(!view.perspective());
    view.ask(ViewAsk::Named(NamedView::Right));
    give(&mut view, 0.0);
    view.advance(0.1, false, &[BLOCK]);
    view.project(true, &[BLOCK]);
    assert!(view.perspective() && view.transition().is_none());
    // The right view, as high at its target as it was: 14.85 / 2 / tan 15° back.
    let back = 14.85 / 2.0 / libm::tan(15f64.to_radians());
    near(view.camera().target, CENTRE, 1e-9);
    near(view.camera().eye, [20.0 + back, 10.0, 5.0], 1e-9);
    // Home, a camera gone back to, and Look At are given in it.
    for ask in [
        ViewAsk::Named(NamedView::Front),
        ViewAsk::face([0.0, -1.0, 0.0]),
        ViewAsk::Fit,
    ] {
        view.ask(ask);
        view.give_asked(Some(BLOCK), &[BLOCK], PANE, Motion::JUMP);
        assert!(matches!(
            view.camera().projection,
            Projection::Perspective { .. }
        ));
    }
    view.return_to(front());
    view.give_asked(Some(BLOCK), &[BLOCK], PANE, Motion::JUMP);
    let back = 29.7 / 2.0 / libm::tan(15f64.to_radians());
    near(view.camera().eye, [20.0, 10.0 - back, 5.0], 1e-9);
    view.project(false, &[BLOCK]);
    assert!(!view.perspective());
    high(view.camera(), 29.7);
}

#[test]
fn a_drag_moves_the_view_as_its_tool_has_it() {
    // 29.7 mm in a pane 540 points high: 0.055 mm a point.
    let mut view = placed();
    let mut drag = |navigation, by| {
        (
            view.dragged(navigation, by, 540.0, &[BLOCK]),
            view.camera().clone(),
        )
    };
    // 40 right and 20 down, the block goes with it: from the front, right is x and up is z.
    let (moved, panned) = drag(Navigation::Pan, [40.0, 20.0]);
    assert!(moved);
    let target = [17.8, 10.0, 6.1];
    from(&panned, target, [0.0, -1.0, 0.0]);
    high(&panned, 29.7);
    // 90 left, half a degree a point: the eye 45° round to the right.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let (moved, orbited) = drag(Navigation::Orbit, [-90.0, 0.0]);
    assert!(moved);
    from(&orbited, target, [s, -s, 0.0]);
    high(&orbited, 29.7);
    // 200 points up, twice as near, about the view's centre however far across the drag went;
    // and 200 down, back. Across alone it's no zoom.
    let (moved, zoomed) = drag(Navigation::Zoom, [70.0, -200.0]);
    assert!(moved);
    from(&zoomed, target, [s, -s, 0.0]);
    high(&zoomed, 14.85);
    let (moved, back) = drag(Navigation::Zoom, [0.0, 200.0]);
    assert!(moved);
    from(&back, target, [s, -s, 0.0]);
    high(&back, 29.7);
    assert_eq!(drag(Navigation::Zoom, [70.0, 0.0]), (false, back));
}

#[test]
fn a_mesh_reaches_its_faces_and_its_edges_points() {
    let mut mesh = Mesh {
        positions: Vec::new(),
        normals: Vec::new(),
        triangles: Vec::new(),
        face_triangles: Vec::new(),
        valid: None,
        edge_points: Vec::new(),
        edge_point_counts: Vec::new(),
        vertex_points: Vec::new(),
    };
    assert_eq!(extent(&mesh), None);
    mesh.positions = vec![[1.0, -2.0, 3.0], [4.0, 5.0, -6.0]];
    mesh.edge_points = vec![[0.0, 9.0, 0.0]];
    assert_eq!(extent(&mesh), Some([[0.0, -2.0, -6.0], [4.0, 9.0, 3.0]]));
}
