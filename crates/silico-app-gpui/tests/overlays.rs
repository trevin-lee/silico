//! What's painted over the viewport, the ViewCube, the triad, and the navigation bar, read back
//! from a picture GPUI's own renderer makes of it on lavapipe, with no window: Linux's alone, as
//! the text system the app's other tests write in is. The shell itself is drawn twice, its view
//! turning and its bar in use; the rest is drawn on a canvas of the test's own.
//!
//! That canvas is 400 × 300 points, 40 in from the picture's left and 30 from its top, two pixels
//! to a point. By hand, from the prototype's numbers: the cube's middle is 16 + 92 / 2 in from the
//! canvas's right and top, at (378, 92), and a half side seen square on is 92 / 3.5 = 26.286
//! points; the triad's origin is 44 in from the canvas's left and bottom, at (84, 286).

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, AppContext as _, Context, Entity, FontWeight, HeadlessAppContext, IntoElement,
    MouseMoveEvent, ParentElement as _, PlatformInput, Render, Styled as _, Window, canvas, div,
    point, px, rgb, size,
};
use silico_app_gpui::{Adapter, Shell, Start, UI_FONT, actions, overlays};
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_protocol::{Camera, Projection};
use silico_ui::navigate::Navigation;
use silico_ui::view_camera::ViewAsk;

mod common;
use common::fake::{BLOCK, sessions};

/// Where the picture's process writes it.
const PICTURE: &str = "SILICO_OVERLAYS_PICTURE";

/// The size of the canvas's picture, and of the shell's, in points, and a picture's pixels to a
/// point.
const SIZE: [usize; 2] = [440, 330];
const SHELL: [usize; 2] = [1344, 634];
const SCALE: usize = 2;

/// The cube's middle, and the triad's origin.
const CUBE: [f32; 2] = [378.0, 92.0];
const TRIAD: [f32; 2] = [84.0, 286.0];

/// What's painted over a canvas `camera` sees, on black.
struct Canvas {
    camera: Camera,
}

impl Render for Canvas {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let camera = self.camera.clone();
        div()
            .size_full()
            .pl(px(40.0))
            .pt(px(30.0))
            .bg(rgb(0x000000))
            .font_family(UI_FONT)
            .font_weight(FontWeight::MEDIUM)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| overlays::paint(bounds, &camera, window, cx),
                )
                .size_full(),
            )
    }
}

/// A picture: its size, in points, and its pixels, each its red, green, blue, and alpha.
struct Picture {
    size: [usize; 2],
    pixels: Vec<u8>,
}

impl Picture {
    /// The colour of the pixel at (`x`, `y`), in points.
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        let [column, row] = [x, y].map(|c| (c * SCALE as f32) as usize);
        let first = 4 * (row * self.size[0] * SCALE + column);
        [0, 1, 2].map(|channel| self.pixels[first + channel])
    }

    /// The least and the most of the places `place` gives the pixels `inked` says are, each by its
    /// middle, in points; `place` gives none for a pixel that isn't looked at.
    fn extent(
        &self,
        place: impl Fn([f32; 2]) -> Option<[f32; 2]>,
        inked: impl Fn([u8; 3]) -> bool,
    ) -> [[f32; 2]; 2] {
        let mut extent = [[f32::MAX; 2], [f32::MIN; 2]];
        for row in 0..self.size[1] * SCALE {
            for column in 0..self.size[0] * SCALE {
                let [x, y] = [column, row].map(|c| (c as f32 + 0.5) / SCALE as f32);
                if let Some(at) = place([x, y])
                    && inked(self.at(x, y))
                {
                    for k in 0..2 {
                        extent[0][k] = extent[0][k].min(at[k]);
                        extent[1][k] = extent[1][k].max(at[k]);
                    }
                }
            }
        }
        extent
    }
}

/// The picture of what `camera` sees on [`Canvas`], for the test `name` ([`picture_of`]).
fn picture(name: &str, camera: Camera) -> Option<Picture> {
    picture_of(name, SIZE, |cx, _| {
        let [width, height] = SIZE.map(|side| px(side as f32));
        cx.open_window(size(width, height), |_, cx| cx.new(|_| Canvas { camera }))
            .unwrap()
            .into()
    })
}

/// The picture, `points` in size, of the window `open` opens, given a directory of its own, for
/// the test `name`: drawn in a run of that test alone on lavapipe; none in that run, which has
/// drawn it. How that run ends isn't looked at, only what it drew: GPUI's renderer keeps its
/// device for the process's life, and lavapipe's threads have met glibc's teardown at an exit
/// (`tests/common`'s `close`).
fn picture_of(
    name: &str,
    points: [usize; 2],
    open: impl FnOnce(&mut HeadlessAppContext, &Path) -> AnyWindowHandle,
) -> Option<Picture> {
    if let Some(path) = std::env::var_os(PICTURE) {
        let text = gpui_renderer_wgpu::CosmicTextSystem::new_without_system_fonts(UI_FONT);
        let mut cx = HeadlessAppContext::with_platform(Arc::new(text), Arc::new(()), || {
            let renderer = gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?;
            Ok(Some(Box::new(renderer)))
        });
        cx.update(|cx| cx.text_system().add_fonts(silico_app_gpui::fonts()))
            .unwrap();
        let path = Path::new(&path);
        let window = open(&mut cx, path.parent().unwrap());
        let picture = cx.capture_screenshot(window).unwrap();
        // Whole or not there at all, whatever comes after.
        let part = path.with_extension("part");
        std::fs::write(&part, picture.into_raw()).unwrap();
        std::fs::rename(&part, path).unwrap();
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("picture");
    let ran = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .envs(silico_render::lavapipe::environment().into_iter().flatten())
        .env(PICTURE, &path)
        .output()
        .unwrap();
    let pixels = std::fs::read(&path).unwrap_or_else(|e| {
        let [out, err] =
            [ran.stdout, ran.stderr].map(|said| String::from_utf8_lossy(&said).into_owned());
        panic!("{name} drew no picture ({e}), {}:\n{out}{err}", ran.status)
    });
    assert_eq!(pixels.len(), 4 * points[0] * points[1] * SCALE * SCALE);
    Some(Picture {
        size: points,
        pixels,
    })
}

/// The shell on the block, seen from the top.
fn on_the_block(
    cx: &mut HeadlessAppContext,
    dir: &Path,
) -> (AnyWindowHandle, Entity<Shell<impl Clients + use<>>>) {
    cx.allow_parking();
    cx.update(gpui_core::init);
    let path = dir.join("block.silico");
    std::fs::write(&path, BLOCK).unwrap();
    let sessions = sessions(dir, &Arc::new(AtomicBool::new(false)));
    let start = Start {
        path: Some(path),
        view: NamedView::Top,
        adapter: Adapter::Software,
        scale: None,
    };
    let mut made = None;
    let [width, height] = SHELL.map(|side| px(side as f32));
    let window = cx
        .open_window(size(width, height), |window, cx| {
            let shell = cx.new(|cx| Shell::new(sessions, start, cx));
            actions::install(&shell, window, cx);
            made = Some(shell.clone());
            cx.new(|cx| gpui_core::Root::new(shell, window, cx))
        })
        .unwrap();
    let shell = made.unwrap();
    let started = Instant::now();
    loop {
        cx.update(|cx| shell.update(cx, |_, cx| cx.notify()));
        cx.run_until_parked();
        let shown = cx.update(|cx| {
            let viewport = shell.read(cx).viewport();
            viewport.ready() && viewport.bodies() == 1 && viewport.camera().is_some()
        });
        if shown {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "no block");
        std::thread::sleep(Duration::from_millis(5));
    }
    (window.into(), shell)
}

/// It asked for the front: its last frame drawn `after` that.
fn turning(cx: &mut HeadlessAppContext, dir: &Path, after: Duration) -> AnyWindowHandle {
    let (window, shell) = on_the_block(cx, dir);
    cx.update(|cx| shell.update(cx, |s, cx| s.look(ViewAsk::Named(NamedView::Front), cx)));
    cx.run_until_parked();
    cx.advance_clock(after);
    cx.update(|cx| shell.update(cx, |_, cx| cx.notify()));
    cx.run_until_parked();
    window
}

/// Orthographic, from `toward` onto the origin, `up` up.
fn looking(toward: [f64; 3], up: [f64; 3]) -> Camera {
    Camera {
        projection: Projection::Orthographic { view_height: 80.0 },
        eye: toward.map(|c| c * 100.0),
        target: [0.0; 3],
        up,
    }
}

/// `pixel` is `colour` (`0xrrggbb`), each channel to within `by`.
#[track_caller]
fn is(pixel: [u8; 3], colour: u32, by: u8) {
    let [_, wanted @ ..] = colour.to_be_bytes();
    assert!(
        pixel.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= by),
        "{pixel:02x?} against {wanted:02x?}"
    );
}

/// `found` is `wanted` to within `by`: the least and the most, across and down.
#[track_caller]
fn spans(found: [[f32; 2]; 2], wanted: [[f32; 2]; 2], by: f32) {
    for (found, wanted) in found.iter().flatten().zip(wanted.iter().flatten()) {
        assert!((found - wanted).abs() <= by, "{found} against {wanted}");
    }
}

/// A face of the cube on the screen: its middle, from the cube's, and how far a half side across
/// it and one down it are, in points.
struct Face {
    middle: [f32; 2],
    across: [f32; 2],
    down: [f32; 2],
}

impl Face {
    /// The picture's point `at` in the face's half sides, across and down from its middle, if
    /// it's well inside its border.
    fn place(&self, at: [f32; 2]) -> Option<[f32; 2]> {
        let [x, y] = [0, 1].map(|k| at[k] - CUBE[k] - self.middle[k]);
        let ([a, b], [c, d]) = (self.across, self.down);
        let size = a * d - b * c;
        let [u, v] = [(x * d - y * c) / size, (y * a - x * b) / size];
        (u.abs() < 0.85 && v.abs() < 0.85).then_some([u, v])
    }

    /// The point `u` half sides across the face and `v` down.
    fn at(&self, u: f32, v: f32) -> [f32; 2] {
        [0, 1].map(|k| CUBE[k] + self.middle[k] + u * self.across[k] + v * self.down[k])
    }
}

/// Whether a pixel is more a label's (#cfcfcf) than a face's (#363535 at the lightest).
fn label(pixel: [u8; 3]) -> bool {
    pixel.iter().all(|&channel| channel >= 0x83)
}

/// How far each word's ink reaches across from the face's middle, in half sides, and down: from
/// Inter Medium's own tables (its advances and outlines, 2816 units to the em), 21 of the face's
/// 128 high, its line's middle 2 of them down, so its capitals, 2048 units high, reach from
/// -0.0913 to 0.1538.
const FRONT: [[f32; 2]; 2] = [[-0.531, -0.0913], [0.5428, 0.1538]];
const RIGHT: [[f32; 2]; 2] = [[-0.4752, -0.0913], [0.487, 0.1538]];
const TOP: [[f32; 2]; 2] = [[-0.3232, -0.0913], [0.3218, 0.1538]];

#[test]
fn from_the_front_the_cube_and_the_triad_are_painted_as_worked_by_hand() {
    let camera = looking([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]);
    let name = "from_the_front_the_cube_and_the_triad_are_painted_as_worked_by_hand";
    let Some(picture) = picture(name, camera) else {
        return;
    };
    // The front face from 351.714 to 404.286 across and 65.714 to 118.286 down: its fill, and
    // nothing past its edges, each a point wide about its rim, and inside each its border, to
    // 1.232 from the rim.
    is(picture.at(378.25, 75.25), 0x303030, 1);
    is(picture.at(410.25, 92.25), 0x000000, 0);
    is(picture.at(378.25, 60.25), 0x000000, 0);
    for [x, y] in [
        [404.25, 92.25],
        [351.75, 70.25],
        [378.25, 65.75],
        [395.25, 118.25],
    ] {
        is(picture.at(x, y), 0x827f7f, 1);
    }
    for [x, y] in [
        [403.25, 92.25],
        [352.75, 75.25],
        [378.25, 66.75],
        [378.25, 117.25],
    ] {
        is(picture.at(x, y), 0x525151, 8);
    }
    // The stubs from 1.02 half sides out at the bottom left, 1.4 long: along X to 388 across,
    // and along Z up to 82; Y's, straight away, is a point, not drawn.
    is(picture.at(365.25, 118.75), 0xff6981, 1);
    is(picture.at(351.25, 100.25), 0x7a95ff, 1);
    is(picture.at(392.25, 119.25), 0x000000, 8);
    is(picture.at(350.75, 80.25), 0x000000, 1);
    // FRONT, the right way up and round: the F's stem runs to its foot at the left, and the T's
    // bar, not its foot, is at the right.
    let face = Face {
        middle: [0.0; 2],
        across: [26.286, 0.0],
        down: [0.0, 26.286],
    };
    spans(picture.extent(|at| face.place(at), label), FRONT, 0.03);
    let inked = |u, v| {
        let [x, y] = face.at(u, v);
        label(picture.at(x, y))
    };
    assert!(inked(-0.515, 0.1) && inked(0.5, -0.0755) && !inked(0.5, 0.1));

    // The triad: X 26 right and Z 26 up, each 2 wide with a round end a point past it, Y seen end
    // on under the dot.
    let [x, y] = TRIAD;
    for along in [5.25, 13.25, 25.25, 26.25] {
        is(picture.at(x + along, y - 0.25), 0xff6981, 1);
        is(picture.at(x + 0.25, y - along), 0x7a95ff, 1);
    }
    is(picture.at(x + 27.25, y - 0.25), 0x000000, 1);
    is(picture.at(x + 0.25, y - 27.25), 0x000000, 1);
    is(picture.at(x + 13.25, y - 1.75), 0x000000, 1);
    is(picture.at(x + 0.25, y + 0.25), 0xcfcfcf, 1);
    is(picture.at(x - 1.25, y + 0.25), 0xcfcfcf, 1);
    // Each letter 9 past its axis's end, its middle there, its capital 7.636 high from 3.5 below:
    // X 6.413 wide, Z 5.492, and Y, at the origin, 6.689.
    let letter = |middle: [f32; 2], half: f32, inked: fn([u8; 3]) -> bool| {
        let near = |at: [f32; 2]| {
            let from = [at[0] - middle[0], at[1] - middle[1]];
            (from[0].abs() < 7.0 && from[1].abs() < 7.0).then_some(from)
        };
        let wanted = [[-half, -4.136], [half, 3.5]];
        spans(picture.extent(near, inked), wanted, 0.8);
    };
    letter([x + 35.0, y], 3.207, |[red, _, _]| red > 0x80);
    letter([x, y - 35.0], 2.746, |[_, _, blue]| blue > 0x80);
    // Y's greener than it's red, which the axes over it and the dot aren't.
    letter([x, y], 3.345, |[red, green, _]| {
        green > 0x50 && u16::from(green) > 2 * u16::from(red)
    });
}

#[test]
fn from_the_top_front_and_right_each_face_is_painted_and_labelled_as_it_lies() {
    let [d, e] = [1.0 / 3f64.sqrt(), 1.0 / 6f64.sqrt()];
    let camera = looking([d, -d, d], [-e, e, 2.0 * e]);
    let name = "from_the_top_front_and_right_each_face_is_painted_and_labelled_as_it_lies";
    let Some(picture) = picture(name, camera) else {
        return;
    };
    // The view's right is (1, 1, 0) / √2 and its up (-1, 1, 2) / √6, so half a side along X is
    // 26.286 / √2 = 18.587 right and 26.286 / √6 = 10.731 down, along Y as far right and up, and
    // along Z twice 10.731, 21.462, up.
    let (x, y, z) = ([18.587, 10.731], [18.587, -10.731], [0.0, -21.462]);
    let back = |[a, b]: [f32; 2]| [-a, -b];
    let faces = [
        (back(y), x, back(z), 0x303030, FRONT),
        (x, y, back(z), 0x2c2b2b, RIGHT),
        (z, x, back(y), 0x363535, TOP),
    ];
    for (middle, across, down, fill, words) in faces {
        let face = Face {
            middle,
            across,
            down,
        };
        // Clear of its label.
        for v in [-0.6, 0.6] {
            let [x, y] = face.at(0.0, v);
            is(picture.at(x, y), fill, 1);
        }
        spans(picture.extent(|at| face.place(at), label), words, 0.05);
    }
}

#[test]
fn the_shell_paints_the_cube_and_the_triad_by_the_camera_it_draws_the_model_with() {
    let name = "the_shell_paints_the_cube_and_the_triad_by_the_camera_it_draws_the_model_with";
    // Halfway in time is halfway there: 45 degrees from the top, down toward the front.
    let after = Duration::from_millis(100);
    let Some(picture) = picture_of(name, SHELL, |cx, dir| turning(cx, dir, after)) else {
        return;
    };
    // The canvas is from (248, 30) to (1048, 570), so the cube's middle is at (986, 92). The edge
    // between its top and its front is drawn across that, where from the top it would be 26.286
    // under it and from the front as far over it: at 20 to the right, clear of both labels, the
    // one line between the top's fill, over it, and the front's.
    let near =
        |[x, y]: [f32; 2]| ((x - 1006.0).abs() < 0.5 && (y - 92.0).abs() < 25.0).then_some([x, y]);
    let edge = picture.extent(near, |pixel| pixel.iter().all(|&channel| channel >= 0x60));
    spans(edge, [[1005.75, 91.75], [1006.25, 92.25]], 0.26);
    is(picture.at(1006.25, 82.25), 0x363535, 1);
    is(picture.at(1006.25, 102.25), 0x303030, 1);
    // The triad's origin, 44 in from the canvas's left and bottom, under its dot; X runs 26 right
    // of it, and Z and Y each 26 cos 45 = 18.385 up, one behind the other, under Z's letter.
    is(picture.at(292.25, 526.25), 0xcfcfcf, 1);
    is(picture.at(305.25, 525.75), 0xff6981, 1);
    let up = |[x, y]: [f32; 2]| {
        ((x - 292.0).abs() < 0.5 && (505.0..523.0).contains(&y)).then_some([x, y])
    };
    let [[_, top], _] = picture.extent(up, |[_, _, blue]| blue > 0x80);
    // A round end a point past it.
    assert!((top - (526.0 - 18.385 - 1.0)).abs() <= 0.75, "{top}");
}

#[test]
fn the_shell_paints_the_nav_bar_in_the_prototypes_colours() {
    let name = "the_shell_paints_the_nav_bar_in_the_prototypes_colours";
    // Orbit chosen, and the pointer on Pan till its tooltip is shown.
    let Some(picture) = picture_of(name, SHELL, |cx, dir| {
        let (window, shell) = on_the_block(cx, dir);
        cx.update(|cx| shell.update(cx, |s, cx| s.choose(Navigation::Orbit, cx)));
        cx.run_until_parked();
        let over = PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(595.5), px(542.0)),
            ..Default::default()
        });
        cx.update_window(window, |_, window, cx| window.dispatch_event(over, cx))
            .unwrap();
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(550));
        cx.run_until_parked();
        window
    }) else {
        return;
    };
    // The bar from (551.5, 526) to (744.5, 558), and its items' places, as tests/shell.rs has
    // them by hand: its border, its fill in its padding, and its separator, from 535 to 549.
    is(picture.at(551.75, 542.25), 0x272626, 1);
    is(picture.at(553.75, 542.25), 0x212121, 1);
    is(picture.at(693.75, 542.25), 0x272626, 1);
    is(picture.at(693.75, 533.25), 0x212121, 1);
    // Each button's fill, clear of its icon, and its icon's strongest pixel, in its middle 14: on,
    // hovered, and neither.
    for (left, fill, strongest) in [
        (555.5, 0x272626, 0xffffff),
        (582.5, 0x2c2b2b, 0xffffff),
        (609.5, 0x212121, 0xcfcfcf),
        (636.5, 0x212121, 0xcfcfcf),
        (663.5, 0x212121, 0xcfcfcf),
    ] {
        is(picture.at(left + 2.75, 533.25), fill, 1);
        let icon = (0..28 * 28).map(|k| {
            let [across, down] = [k % 28, k / 28].map(|k| k as f32 / 2.0 + 0.25);
            picture.at(left + 6.0 + across, 535.0 + down)
        });
        is(icon.max().unwrap(), strongest, 2);
    }
    // Fit's icon has a corner's stroke at (3, 5) of its 20, 14 points across, and nothing at
    // (10, 5), where Look At's arrow is, which has nothing at Fit's.
    for (left, stroke, nothing) in [(642.5, 3.0, 10.0), (669.5, 10.0, 3.0)] {
        let at = |x: f32| picture.at(left + 0.7 * x + 0.1, 538.75);
        is(at(stroke), 0xcfcfcf, 2);
        is(at(nothing), 0x212121, 1);
    }
    // Under each, its shadow, by its Gaussian: how much of the shadow is at a point, of what's
    // clear of it at another. The bar's, half black, from 530 to 562, deviates by 7: at 559.25,
    // clear of the tooltip, 0.3929 of that inside it, 0.6528; and at 569.25, 1.0357 of it out,
    // 0.1502. The tooltip's is black at 60%, from 567 to 597, and deviates by 9: at 593.25, 0.4167
    // inside and 2.9167 from its top, 0.6598; and at 603.25, 0.6944 out, 0.2437.
    for (at, clear, of_it, black) in [
        ([578.25, 559.25], [450.25, 540.25], 0.6528, 128.0 / 255.0),
        ([578.25, 569.25], [450.25, 540.25], 0.1502, 128.0 / 255.0),
        ([680.25, 593.25], [1000.25, 593.25], 0.6598, 0.6),
        ([680.25, 603.25], [1000.25, 603.25], 0.2437, 0.6),
    ] {
        let clear = picture.at(clear[0], clear[1]).map(f64::from);
        for (found, clear) in picture.at(at[0], at[1]).iter().zip(clear) {
            let wanted = clear * (1.0 - of_it * black);
            assert!(
                (f64::from(*found) - wanted).abs() <= 1.0,
                "{found} against {wanted} at {at:?}"
            );
        }
    }
    // The tooltip, 1 past the pointer and 18 under that, its caps under its border and its padding,
    // 1 and 6, from 568 to 584: a border of 1, its fill, and a border of 2 at its foot, across
    // Middle-drag's cap, and its words' strongest pixel.
    for (y, colour) in [
        (568.25, 0x525151),
        (569.25, 0x272626),
        (581.75, 0x272626),
        (582.25, 0x525151),
        (583.75, 0x525151),
    ] {
        is(picture.at(680.25, y), colour, 1);
    }
    let words = (0..80 * 24).map(|k| {
        let [across, down] = [k % 80, k / 80].map(|k| k as f32 / 2.0 + 0.25);
        picture.at(660.0 + across, 570.0 + down)
    });
    is(words.max().unwrap(), 0xe0dfdf, 2);
    // Those are over that border, which the drop of the g comes down to: 2.2 under its baseline,
    // at 580.8.
    let foot = |[x, y]: [f32; 2]| {
        ((606.0..720.0).contains(&x) && (582.0..583.0).contains(&y)).then_some([x, y])
    };
    let words = picture.extent(foot, |pixel| pixel.iter().all(|&channel| channel >= 0xa0));
    assert!(words[0][0] < words[1][0], "the border cuts the g off");
}
