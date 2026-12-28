//! What's painted over the viewport, the ViewCube and the triad, read back from a picture GPUI's
//! own renderer makes of it on lavapipe, with no window: Linux's alone, as the text system the
//! app's other tests write in is.
//!
//! The canvas is 400 × 300 points, 40 in from the picture's left and 30 from its top, two pixels
//! to a point. By hand, from the prototype's numbers: the cube's middle is 16 + 92 / 2 in from the
//! canvas's right and top, at (378, 92), and a half side seen square on is 92 / 3.5 = 26.286
//! points; the triad's origin is 44 in from the canvas's left and bottom, at (84, 286).

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use gpui::{
    AppContext as _, Context, FontWeight, HeadlessAppContext, IntoElement, ParentElement as _,
    Render, Styled as _, Window, canvas, div, px, rgb, size,
};
use silico_app_gpui::{UI_FONT, overlays};
use silico_protocol::{Camera, Projection};

/// Where the picture's process writes it.
const PICTURE: &str = "SILICO_OVERLAYS_PICTURE";

/// The picture's size, in points, and its pixels to a point.
const SIZE: [usize; 2] = [440, 330];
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

/// A picture's pixels, each its red, green, blue, and alpha.
struct Picture(Vec<u8>);

impl Picture {
    /// The colour of the pixel at (`x`, `y`), in points.
    fn at(&self, x: f32, y: f32) -> [u8; 3] {
        let [column, row] = [x, y].map(|c| (c * SCALE as f32) as usize);
        let first = 4 * (row * SIZE[0] * SCALE + column);
        [self.0[first], self.0[first + 1], self.0[first + 2]]
    }

    /// The least and the most of the places `place` gives the pixels `inked` says are, each by its
    /// middle, in points; `place` gives none for a pixel that isn't looked at.
    fn extent(
        &self,
        place: impl Fn([f32; 2]) -> Option<[f32; 2]>,
        inked: impl Fn([u8; 3]) -> bool,
    ) -> [[f32; 2]; 2] {
        let mut extent = [[f32::MAX; 2], [f32::MIN; 2]];
        for row in 0..SIZE[1] * SCALE {
            for column in 0..SIZE[0] * SCALE {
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

/// The picture `camera` sees, for the test `name`, drawn in a run of that test alone on lavapipe;
/// none in that run, which has drawn it. How that run ends isn't looked at, only what it drew:
/// GPUI's renderer keeps its device for the process's life, and lavapipe's threads have met
/// glibc's teardown at an exit (`tests/common`'s `close`).
fn picture(name: &str, camera: Camera) -> Option<Picture> {
    if let Some(path) = std::env::var_os(PICTURE) {
        let text = gpui_renderer_wgpu::CosmicTextSystem::new_without_system_fonts(UI_FONT);
        let mut cx = HeadlessAppContext::with_platform(Arc::new(text), Arc::new(()), || {
            let renderer = gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?;
            Ok(Some(Box::new(renderer)))
        });
        cx.update(|cx| cx.text_system().add_fonts(silico_app_gpui::fonts()))
            .unwrap();
        let [width, height] = SIZE.map(|side| px(side as f32));
        let window = cx
            .open_window(size(width, height), |_, cx| cx.new(|_| Canvas { camera }))
            .unwrap();
        let picture = cx.capture_screenshot(window.into()).unwrap();
        // Whole or not there at all, whatever comes after.
        let part = std::path::Path::new(&path).with_extension("part");
        std::fs::write(&part, picture.into_raw()).unwrap();
        std::fs::rename(&part, &path).unwrap();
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
    assert_eq!(pixels.len(), 4 * SIZE[0] * SIZE[1] * SCALE * SCALE);
    Some(Picture(pixels))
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
