//! The look's values both apps draw with, as plain sRGB (docs/design/gpui-port.md, section 5):
//! the approved prototype's (docs/design/m5-ui/DESIGN.md, *Tokens*), each an [`Rgba8`], which
//! the egui app's `theme` turns into egui's colours and the GPUI app's into GPUI's, and which
//! `silico-render`'s frames take as they are ([`rgb_of`] for those it takes without alpha).
//! Rerun's greys, the surfaces, text, selection, and state colours the GPUI app draws so far,
//! the axes, the sketch states' colours, the viewport's, its overlays', the bar buttons', the key
//! caps', and the tooltips', and how long its view transitions take. The egui app's other tokens
//! move here as the panes that use them are ported.
//!
//! The values are Rerun's design tokens, from `re_ui` 0.38.1 (`data/dark_theme.ron`,
//! `data/color_table.ron`, and `src/design_tokens.rs`), but for the few the prototype proposes
//! and the maintainer approved (2026-11-01), each said where it's defined. They are
//! Copyright (c) 2022 Rerun Technologies AB <opensource@rerun.io>, and used under its terms:
//! licensed under either of the Apache License, Version 2.0
//! (<http://www.apache.org/licenses/LICENSE-2.0>) or the MIT license
//! (<http://opensource.org/licenses/MIT>), at your option. Under the MIT license:
//!
//! > Permission is hereby granted, free of charge, to any person obtaining a copy of this
//! > software and associated documentation files (the "Software"), to deal in the Software
//! > without restriction, including without limitation the rights to use, copy, modify,
//! > merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
//! > permit persons to whom the Software is furnished to do so, subject to the following
//! > conditions: The above copyright notice and this permission notice shall be included in
//! > all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS",
//! > WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
//! > WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN
//! > NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR
//! > OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
//! > OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

use silico_core::sketch_states::SketchState;

// ---- Colour and shadow forms ----

/// A colour as the renderer takes it: sRGB red, green, and blue, and alpha (not
/// premultiplied).
pub type Rgba8 = [u8; 4];

/// An opaque [`Rgba8`] from its hex value, `0xrrggbb`.
pub const fn rgba8(rgb: u32) -> Rgba8 {
    let [_, r, g, b] = rgb.to_be_bytes();
    [r, g, b, 0xff]
}

/// `colour`'s red, green, and blue, its alpha left out: the form the renderer's look, tints,
/// and outlines take.
pub const fn rgb_of(colour: Rgba8) -> [u8; 3] {
    let [r, g, b, _] = colour;
    [r, g, b]
}

/// A shadow a box casts, as CSS's `box-shadow` has it: how far right and down it falls, its blur's
/// radius (twice its Gaussian's standard deviation), and its colour, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shadow {
    pub offset: [i8; 2],
    pub blur: u8,
    pub colour: Rgba8,
}

// ---- Rerun's greys (`color_table.ron`'s Gray scale), which the tokens below name ----

/// Gray.0.
pub const GRAY_0: Rgba8 = rgba8(0x000000);
/// Gray.100.
pub const GRAY_100: Rgba8 = rgba8(0x0d0d0d);
/// Gray.150.
pub const GRAY_150: Rgba8 = rgba8(0x171717);
/// Gray.200.
pub const GRAY_200: Rgba8 = rgba8(0x212121);
/// Gray.250.
pub const GRAY_250: Rgba8 = rgba8(0x272626);
/// Gray.300.
pub const GRAY_300: Rgba8 = rgba8(0x2c2b2b);
/// Gray.350.
pub const GRAY_350: Rgba8 = rgba8(0x525151);
/// Gray.400.
pub const GRAY_400: Rgba8 = rgba8(0x646363);
/// Gray.500.
pub const GRAY_500: Rgba8 = rgba8(0x827f7f);
/// Gray.550.
pub const GRAY_550: Rgba8 = rgba8(0x939090);
/// Gray.600.
pub const GRAY_600: Rgba8 = rgba8(0x9f9f9f);
/// Gray.700.
pub const GRAY_700: Rgba8 = rgba8(0xbfbfbf);
/// Gray.750.
pub const GRAY_750: Rgba8 = rgba8(0xcfcfcf);
/// Gray.800.
pub const GRAY_800: Rgba8 = rgba8(0xe0dfdf);
/// Gray.850.
pub const GRAY_850: Rgba8 = rgba8(0xe6e6e5);
/// Gray.900.
pub const GRAY_900: Rgba8 = rgba8(0xeeeeed);
/// Gray.1000.
pub const GRAY_1000: Rgba8 = rgba8(0xffffff);

// ---- Surfaces ----

/// The side panels' background (`panel_bg_color`, Gray.100).
pub const PANEL_BG: Rgba8 = GRAY_100;
/// The timeline's and the status bar's background (`bottom_bar_color`, Gray.150).
pub const BOTTOM_BAR_BG: Rgba8 = GRAY_150;
/// The 1 px border between panels, and separators (`widget_noninteractive_bg_stroke`,
/// Gray.250).
pub const PANEL_BORDER: Rgba8 = GRAY_250;
/// Menus', dialogs', and the navigation bar's background (`floating_color`, Gray.200).
pub const FLOATING_BG: Rgba8 = GRAY_200;
/// A button's background at rest, and a toolbar button's hovered
/// (`widget_inactive_bg_fill`, Gray.300).
pub const WIDGET_BG: Rgba8 = GRAY_300;

// ---- Text ----

/// Labels, hints, units, and section headers (`text_subdued`, Gray.550).
pub const TEXT_SUBDUED: Rgba8 = GRAY_550;
/// Disabled text and icons (`text_readonly`, Gray.400: the prototype's `.ab-btn:disabled`,
/// `.tb-btn:disabled`, and `.menu .mi:disabled`).
pub const TEXT_DISABLED: Rgba8 = GRAY_400;
/// A browser row's name (`list_item_default_text`, Gray.700).
pub const TEXT_ROW: Rgba8 = GRAY_700;
/// Body text (`text_default`, Gray.750).
pub const TEXT_DEFAULT: Rgba8 = GRAY_750;
/// Titles, and values that matter (`text_strong`, Gray.1000).
pub const TEXT_STRONG: Rgba8 = GRAY_1000;

// ---- Selection ----

/// A selected row's, the active tool's, and the selection's fill (`selection_bg_fill`,
/// Blue.500).
pub const SELECTION_BG: Rgba8 = rgba8(0x186add);
/// Text on [`SELECTION_BG`] (`selection_stroke_color`, `text_color_on_primary`, Blue.900).
pub const ON_SELECTION: Rgba8 = rgba8(0xf0f2ff);

// ---- States ----

/// Error text and icons (Red.550; approved, since `#ab0116` is too dark for text on black).
pub const ERROR_TEXT: Rgba8 = rgba8(0xff3865);
/// A blocked feature's mark, and warnings (`warn_fg_color`, `#ff7a0c`).
pub const WARNING: Rgba8 = rgba8(0xff7a0c);

// ---- Axes: the grid's, the triad's, and the view cube's stubs (`axis_color_x/y/z`) ----

/// X (Red.600).
pub const AXIS_X: Rgba8 = rgba8(0xff6981);
/// Y (Green.600).
pub const AXIS_Y: Rgba8 = rgba8(0x00b266);
/// Z (Blue.600).
pub const AXIS_Z: Rgba8 = rgba8(0x7a95ff);

// ---- Sketches: definition states as SolidWorks means them, in the dark theme's colours ----

/// Under defined (Blue.600, [`AXIS_Z`]'s blue).
pub const SKETCH_UNDER_DEFINED: Rgba8 = AXIS_Z;
/// Fully defined (Gray.900: SolidWorks' black on a dark canvas).
pub const SKETCH_FULLY_DEFINED: Rgba8 = GRAY_900;
/// Over defined, and unsolvable ([`ERROR_TEXT`]'s red).
pub const SKETCH_OVER_DEFINED: Rgba8 = ERROR_TEXT;
/// Invalid geometry (approved; `re_ui` has no yellow).
pub const SKETCH_INVALID: Rgba8 = rgba8(0xf2c94c);

/// The colour a sketch in `state` is drawn and worded in, wherever it shows (sketch mode's
/// status, a shown sketch's lines): DESIGN.md's *Sketch definition states*, under defined
/// [`SKETCH_UNDER_DEFINED`], fully defined [`SKETCH_FULLY_DEFINED`], over defined and
/// unsolvable [`SKETCH_OVER_DEFINED`], invalid [`SKETCH_INVALID`].
pub fn sketch_state_colour(state: SketchState) -> Rgba8 {
    match state {
        SketchState::UnderDefined => SKETCH_UNDER_DEFINED,
        SketchState::FullyDefined => SKETCH_FULLY_DEFINED,
        SketchState::OverDefined | SketchState::NoSolution => SKETCH_OVER_DEFINED,
        SketchState::Invalid => SKETCH_INVALID,
    }
}

// ---- The window's parts, in points ----

/// The application bar's height: `re_ui`'s 28, and 2 for macOS's traffic lights.
pub const TOP_BAR_HEIGHT: f32 = 30.0;
/// A pane's title row, and a tab bar's (`title_bar_height`).
pub const TITLE_BAR_HEIGHT: f32 = 24.0;
/// The timeline's height.
pub const TIMELINE_HEIGHT: f32 = 40.0;
/// The status bar's height.
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
/// Section headers, uppercase, and small text.
pub const HEADER_SIZE: f32 = 11.0;
/// A banner's place over the canvas, from its left and top (`.canvas-banner`), and the least
/// width it keeps (a proposal: the prototype's canvas is never narrow).
pub const BANNER_MARGIN: f32 = 10.0;
pub const BANNER_MIN_WIDTH: f32 = 320.0;
/// The canvas's least width: room for a banner at its least, [`BANNER_MARGIN`] at each side
/// (340). The side panes give width back before the canvas goes below it.
pub const CANVAS_MIN_WIDTH: f32 = BANNER_MIN_WIDTH + 2.0 * BANNER_MARGIN;

// ---- The viewport: plain values the apps pass to the renderer's frames ----

/// The canvas: a vertical gradient, soft charcoal along its top to a lighter grey along its
/// bottom, as Fusion's dark theme's canvas is (Trevin's change of 2026-11-09, DESIGN.md's
/// *Changes since approval*: a black canvas "looks like the void"), in place of `re_ui`'s
/// `viewport_background`, Gray.0, then darkened by him the same day once he saw it: its
/// first ends, #1e1f22 and #3a3c41, were "too light". Each end its own constant, to be set
/// from a screenshot.
pub const VIEWPORT_BG_TOP: Rgba8 = rgba8(0x141517);
pub const VIEWPORT_BG_BOTTOM: Rgba8 = rgba8(0x2a2c30);
/// A body's colour (the prototype's; `re_ui` has none), as the renderer takes it (the egui
/// app's `renderer::look`).
pub const VIEWPORT_BODY: Rgba8 = rgba8(0xb9c0ca);
/// A body's edges (the prototype's).
pub const VIEWPORT_EDGE: Rgba8 = rgba8(0x101010);
/// Their width, in points: drawn and picked so.
pub const VIEWPORT_EDGE_WIDTH: f32 = 1.5;
/// A shown sketch's curves drawn among the bodies (the prototype's `syncSketchLines`
/// lines), their width in points.
pub const VIEWPORT_SKETCH_WIDTH: f32 = 1.5;
/// A hovered face's tint: white, mixed in at [`VIEWPORT_HOVER_TINT_AMOUNT`].
pub const VIEWPORT_HOVER_TINT: Rgba8 = rgba8(0xffffff);
/// How much of [`VIEWPORT_HOVER_TINT`] a hovered face takes.
pub const VIEWPORT_HOVER_TINT_AMOUNT: f32 = 0.28;
/// A hovered edge, drawn as a selected one is wide ([`VIEWPORT_SELECTION_EDGE_WIDTH`]; the
/// prototype's is 3: the egui app's `renderer::look`'s SEAM).
pub const VIEWPORT_HOVER_EDGE: Rgba8 = rgba8(0xffffff);
/// A selected face's tint, mixed in at [`VIEWPORT_SELECTION_TINT_AMOUNT`]: the prototype's
/// own blue, a little brighter than [`SELECTION_BG`] so it reads on a lit grey body.
pub const VIEWPORT_SELECTION_TINT: Rgba8 = rgba8(0x2f7bff);
/// How much of [`VIEWPORT_SELECTION_TINT`] a selected face takes.
pub const VIEWPORT_SELECTION_TINT_AMOUNT: f32 = 0.55;
/// A selected edge (the prototype's).
pub const VIEWPORT_SELECTION_EDGE: Rgba8 = rgba8(0x5b95ff);
/// A selected edge's width, in points: its stroke, [`VIEWPORT_EDGE_WIDTH`], and its outline
/// either side (the egui app's `renderer::look`).
pub const VIEWPORT_SELECTION_EDGE_WIDTH: f32 = 3.5;

/// How long a view transition takes, in seconds (DESIGN.md's *egui mapping*: "a 200 ms view
/// transition"; the prototype's `animateTo` takes 220 ms by default, DESIGN.md the 200):
/// Home, Fit, a named view, a ViewCube click, and Look At ease to their view over it
/// (`crate::transition`). The app's own, not egui's `animation_time`, which only says
/// whether the view moves at all (0: it jumps).
pub const VIEW_TRANSITION_SECONDS: f64 = 0.2;

// ---- The viewport's overlays: the ViewCube, the triad, the view label, and the navigation bar ----

/// The ViewCube's side, and its margin from the canvas's top and right (the prototype's
/// viewport.js:101, `CUBE` and `CUBE_M`).
pub const VIEW_CUBE_SIDE: f32 = 92.0;
pub const VIEW_CUBE_MARGIN: f32 = 16.0;

/// The ViewCube's two buttons, Home view and its options' ▾ (app.js's `renderCanvasUI`, the
/// `home3d` and `cubeMenu` buttons): bar buttons (`.ab-btn`) in a column at the cube's left,
/// its right 4 left of the cube (`right: 16 + 92 + 4`) and its top level with the cube's
/// (`top: 16px`), 2 apart (`gap: 2px`), each filled Gray.200 at rest and hovered alike (an
/// inline `background`, over `.ab-btn:hover`'s).
pub const VIEW_CUBE_BUTTONS_GAP: f32 = 4.0;
pub const VIEW_CUBE_BUTTONS_SPACING: f32 = 2.0;
pub const VIEW_CUBE_BUTTON_BG: Rgba8 = GRAY_200;

/// Where the ViewCube's menu opens, from the ▾'s bottom left corner (interact.js's
/// `cubeMenu(r.left - 150, r.bottom + 2)`), and from a right click on the cube
/// (`onCubeMenu`'s `e.clientX - 160, e.clientY`): its top left corner there.
pub const VIEW_CUBE_MENU_FROM_BUTTON: [f32; 2] = [-150.0, 2.0];
pub const VIEW_CUBE_MENU_FROM_CLICK: [f32; 2] = [-160.0, 0.0];

/// The ViewCube's faces' fills (viewport.js's `buildCube`): the right and left alike
/// (Gray.300), the top lightest, the bottom darkest (Gray.200), the front and back between.
pub const VIEW_CUBE_SIDE_FILL: Rgba8 = GRAY_300;
pub const VIEW_CUBE_TOP_FILL: Rgba8 = rgba8(0x363535);
pub const VIEW_CUBE_BOTTOM_FILL: Rgba8 = GRAY_200;
pub const VIEW_CUBE_FRONT_FILL: Rgba8 = rgba8(0x303030);
pub const VIEW_CUBE_BACK_FILL: Rgba8 = rgba8(0x262626);
/// The border just inside each face's edge, and its width as a part of the face's side: the
/// prototype's face is a 128 px texture stroked 3 px wide at its rim in Gray.350
/// (viewport.js's `label`: `strokeRect(1.5, 1.5, 125, 125)`, `lineWidth = 3`).
pub const VIEW_CUBE_BORDER: Rgba8 = GRAY_350;
pub const VIEW_CUBE_BORDER_WIDTH: f32 = 3.0 / 128.0;
/// A face's label: its words in capitals in Gray.750, Inter Medium 21 px high on the
/// face's 128, given as a part of the face's side, and its middle 2 px of the 128 below the
/// face's (viewport.js's `label`: `fillText(text, 64, 66)`, its baseline `middle`).
pub const VIEW_CUBE_LABEL: Rgba8 = GRAY_750;
pub const VIEW_CUBE_LABEL_SIZE: f32 = 21.0 / 128.0;
pub const VIEW_CUBE_LABEL_DROP: f32 = 2.0 / 128.0;
/// The cube's edges, each drawn once over its faces: a WebGL line's 1 pixel, here 1 point,
/// in Gray.500 (viewport.js's `buildCube`, its `EdgesGeometry` in `#827f7f`).
pub const VIEW_CUBE_EDGE: Rgba8 = GRAY_500;
pub const VIEW_CUBE_EDGE_WIDTH: f32 = 1.0;
/// The cube's axis stubs at its corner, each in its axis's colour ([`AXIS_X`], [`AXIS_Y`],
/// [`AXIS_Z`]), a WebGL line's 1 pixel, here 1 point (viewport.js's `buildCube`, `ax`).
pub const VIEW_CUBE_STUB_WIDTH: f32 = 1.0;

/// The triad's origin, as far in from the canvas's left as up from its bottom
/// (viewport.js's `drawOverlay`: `ox = 44, oy = h - 44`).
pub const TRIAD_INSET: f32 = 44.0;
/// An axis's length on the screen square across the view, each shorter by how far it points
/// along it (`L = 26`).
pub const TRIAD_LENGTH: f32 = 26.0;
/// An axis's stroke, in its colour ([`AXIS_X`], [`AXIS_Y`], [`AXIS_Z`]), its ends round
/// (`stroke-width="2" stroke-linecap="round"`).
pub const TRIAD_WIDTH: f32 = 2.0;
/// How far past an axis's end its letter stands, along it (`L + 9`); how far below that the
/// letter's baseline is (`ly + 3.5`), the letter's middle across there (`text-anchor:
/// middle`); and its size (`font-size="10.5"`), in its axis's colour.
pub const TRIAD_LABEL_PAST: f32 = 9.0;
pub const TRIAD_LABEL_DROP: f32 = 3.5;
pub const TRIAD_LABEL_SIZE: f32 = 10.5;
/// The dot over the origin, drawn last: its radius and its fill (`<circle r="2"
/// fill="#cfcfcf"/>`, Gray.750).
pub const TRIAD_ORIGIN_RADIUS: f32 = 2.0;
pub const TRIAD_ORIGIN_FILL: Rgba8 = GRAY_750;

/// The view label beside the triad (styles.css's `.view-label`, at `left: 82px` as app.js's
/// `renderCanvasUI` places it): its line's left, in from the canvas's left; its line's
/// bottom, up from the canvas's bottom (`bottom: 12px`); and its line's height (the body's
/// 16).
pub const VIEW_LABEL_LEFT: f32 = 82.0;
pub const VIEW_LABEL_BOTTOM: f32 = 12.0;
pub const VIEW_LABEL_LINE_HEIGHT: f32 = 16.0;
/// Its words: small text (`--fs-small`, 11) in Gray.500 (`--g500`).
pub const VIEW_LABEL_SIZE: f32 = 11.0;
pub const VIEW_LABEL_TEXT: Rgba8 = GRAY_500;

/// The navigation bar's margin from the canvas's bottom, about its middle (styles.css's
/// `.nav-bar`), and its frame: Gray.200 inside a 1 Gray.250 border, its corners
/// [`NORMAL_CORNER_RADIUS`], 3 of padding inside that, 1 between its items, and its shadow
/// (`0 4px 14px`, black at half).
pub const NAVIGATION_BAR_MARGIN: f32 = 12.0;
pub const NAVIGATION_BAR_BG: Rgba8 = FLOATING_BG;
pub const NAVIGATION_BAR_BORDER: Rgba8 = PANEL_BORDER;
pub const NAVIGATION_BAR_PADDING: f32 = 3.0;
pub const NAVIGATION_BAR_GAP: f32 = 1.0;
pub const NAVIGATION_BAR_SHADOW: Shadow = Shadow {
    offset: [0, 4],
    blur: 14,
    colour: [0, 0, 0, 128],
};
/// A navigation bar button's height and least width (`.nav-bar .ab-btn`: 24 and 26), and its
/// separator's height and its margin at each side (`.nav-bar .ab-sep`: 14 and 3), 1 wide in the
/// border's colour.
pub const NAVIGATION_BAR_BUTTON_HEIGHT: f32 = 24.0;
pub const NAVIGATION_BAR_BUTTON_WIDTH: f32 = 26.0;
pub const NAVIGATION_BAR_SEPARATOR_HEIGHT: f32 = 14.0;
pub const NAVIGATION_BAR_SEPARATOR_MARGIN: f32 = 3.0;

// ---- Corners ----

/// Buttons' and frames' corners (`re_ui`'s `normal_corner_radius`, the prototype's `--r`).
pub const NORMAL_CORNER_RADIUS: u8 = 6;
/// Small controls' corners (`re_ui`'s `small_corner_radius`, the prototype's `--r-sm`).
pub const SMALL_CORNER_RADIUS: u8 = 4;

// ---- Bar buttons (`.ab-btn`): the app bar's, the ViewCube's, and the navigation bar's ----

/// A bar button's padding at its sides, and the gap between its icons and its text; its corners
/// are [`SMALL_CORNER_RADIUS`].
pub const APP_BAR_BUTTON_PADDING: f32 = 5.0;
pub const APP_BAR_BUTTON_GAP: f32 = 4.0;
/// A bar button hovered (`.ab-btn:hover`, Gray.300), which outweighs one on, as Home is on the
/// start page and a chosen tool is (`.ab-btn.on`, Gray.250); each draws its icon and text
/// [`TEXT_STRONG`]. At rest it has no fill and is [`TEXT_DEFAULT`].
pub const APP_BAR_BUTTON_HOVER_BG: Rgba8 = WIDGET_BG;
pub const APP_BAR_BUTTON_ON_BG: Rgba8 = GRAY_250;

// ---- Key caps (`.kbd`) ----

/// A key cap's fill (Gray.250), its outline (Gray.350), and its text (Gray.800) and its size.
pub const KEY_CAP_BG: Rgba8 = GRAY_250;
pub const KEY_CAP_STROKE: Rgba8 = GRAY_350;
pub const KEY_CAP_TEXT: Rgba8 = GRAY_800;
pub const KEY_CAP_TEXT_SIZE: f32 = 10.5;
/// A key cap's height and least width, its padding at each side of its text, and its border's
/// width at its top and sides, inside its width and height as `.kbd`'s `border-box` has them.
pub const KEY_CAP_HEIGHT: f32 = 16.0;
pub const KEY_CAP_MIN_WIDTH: f32 = 16.0;
pub const KEY_CAP_PADDING: f32 = 4.0;
pub const KEY_CAP_BORDER: f32 = 1.0;
/// A key cap's border at its bottom (`.kbd { border-bottom-width: 2px }`), in every key cap, a
/// button's (`.btn .kbd`) too.
pub const KEY_CAP_BORDER_BOTTOM: f32 = 2.0;
/// A key cap's line (`.kbd { line-height: 16px }`), from under its top border: its words sit in
/// its middle, a top border's width below the cap's.
pub const KEY_CAP_LINE_HEIGHT: f32 = 16.0;
/// A key cap's corners, and the space between two caps of one shortcut (`.keys`).
pub const KEY_CAP_CORNER_RADIUS: u8 = 3;
pub const KEY_CAP_GAP: f32 = 2.0;

// ---- Tooltips (`.tooltip`) ----

/// A tooltip's padding inside its 1 border, at its sides and over and under (`6px 8px`), its
/// corners, and its shadow (`0 6px 18px`, black at 60%).
pub const TOOLTIP_PADDING: [i8; 2] = [8, 6];
pub const TOOLTIP_CORNER_RADIUS: u8 = SMALL_CORNER_RADIUS;
pub const TOOLTIP_SHADOW: Shadow = Shadow {
    offset: [0, 6],
    blur: 18,
    colour: [0, 0, 0, 153],
};
/// The gap between a tooltip's title and its key caps, at least (`.tt-title`), and between its
/// title and its description (`.tt-desc`).
pub const TOOLTIP_TITLE_GAP: f32 = 8.0;
pub const TOOLTIP_DESCRIPTION_GAP: f32 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hex_value_is_its_bytes_opaque_and_rgb_of_drops_the_alpha() {
        assert_eq!(rgba8(0x186add), [0x18, 0x6a, 0xdd, 0xff]);
        assert_eq!(rgba8(0x000000), [0, 0, 0, 0xff]);
        // A byte past the colour's three is no part of it.
        assert_eq!(rgba8(0xab123456), [0x12, 0x34, 0x56, 0xff]);
        assert_eq!(rgb_of([0x2f, 0x7b, 0xff, 0x80]), [0x2f, 0x7b, 0xff]);
        assert_eq!(rgb_of(rgba8(0xb9c0ca)), [0xb9, 0xc0, 0xca]);
    }

    #[test]
    fn a_sketchs_colour_is_its_states_as_design_md_gives_them() {
        // Typed from DESIGN.md's *Sketch definition states* (sketch.js's `COL` has the same).
        for (state, want) in [
            (SketchState::UnderDefined, [0x7a, 0x95, 0xff, 0xff]),
            (SketchState::FullyDefined, [0xee, 0xee, 0xed, 0xff]),
            (SketchState::OverDefined, [0xff, 0x38, 0x65, 0xff]),
            (SketchState::NoSolution, [0xff, 0x38, 0x65, 0xff]),
            (SketchState::Invalid, [0xf2, 0xc9, 0x4c, 0xff]),
        ] {
            assert_eq!(sketch_state_colour(state), want, "{state:?}");
        }
    }
}
