//! The colours the spike draws with: the approved prototype's (docs/design/m5-ui/), the
//! values the egui app's `theme` holds, written here as plain sRGB so this crate needn't link
//! egui. The port moves the theme into a module of its own both apps read (docs/design/
//! gpui-port.md, section 5); until then these are copies, most named after their egui twins.
//!
//! Most of them are Rerun's design tokens, from `re_ui` 0.38.1 (`data/dark_theme.ron`,
//! `data/color_table.ron`, and `src/design_tokens.rs`), as the egui app's are. They are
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

/// `PANEL_BG`, the panes' fill (GRAY_100).
pub const PANEL_BG: u32 = 0x0d0d0d;
/// `BOTTOM_BAR_BG` (GRAY_150), the timeline's bar.
pub const BOTTOM_BAR_BG: u32 = 0x171717;
/// `PANEL_BORDER` (GRAY_250).
pub const PANEL_BORDER: u32 = 0x272626;
/// `TEXT_ROW` (GRAY_700).
pub const TEXT_ROW: u32 = 0xbfbfbf;
/// `TEXT_SUBDUED` (GRAY_550).
pub const TEXT_SUBDUED: u32 = 0x939090;
/// `TEXT_DISABLED` (GRAY_400).
pub const TEXT_DISABLED: u32 = 0x646363;
/// `WARNING`.
pub const WARNING: u32 = 0xff7a0c;
/// `ERROR_TEXT`.
pub const ERROR_TEXT: u32 = 0xff3865;

/// The viewport's background: the middle of the prototype's viewport gradient (0x141517 to
/// 0x2a2c30, `VIEWPORT_BG_*`), which the spike draws flat. Also the colour the window shows
/// where the viewport's view hasn't caught up with its pane, as the window is resized.
pub const VIEWPORT_BG: u32 = 0x1f2023;
/// `VIEWPORT_BODY`, `VIEWPORT_EDGE`, and `VIEWPORT_EDGE_WIDTH`: the bodies' look.
pub const VIEWPORT_BODY: [u8; 3] = [0xb9, 0xc0, 0xca];
pub const VIEWPORT_EDGE: [u8; 3] = [0x10, 0x10, 0x10];
pub const VIEWPORT_EDGE_WIDTH: f32 = 1.5;
/// `VIEWPORT_SELECTION_TINT` and its amount: a selected face's tint.
pub const VIEWPORT_SELECTION_TINT: [u8; 3] = [0x2f, 0x7b, 0xff];
pub const VIEWPORT_SELECTION_TINT_AMOUNT: f32 = 0.55;
/// `VIEWPORT_SELECTION_EDGE` and its width: a selected edge's outline.
pub const VIEWPORT_SELECTION_EDGE: [u8; 3] = [0x5b, 0x95, 0xff];
pub const VIEWPORT_SELECTION_EDGE_WIDTH: f32 = 3.5;
/// `VIEWPORT_HOVER_EDGE`.
pub const VIEWPORT_HOVER_EDGE: [u8; 3] = [0xff, 0xff, 0xff];
/// `VIEWPORT_SKETCH_WIDTH`: a shown sketch's lines.
pub const VIEWPORT_SKETCH_WIDTH: f32 = 1.5;
/// `SKETCH_UNDER_DEFINED` (`AXIS_Z`), `SKETCH_FULLY_DEFINED` (GRAY_900), `SKETCH_OVER_DEFINED`
/// (`ERROR_TEXT`), and `SKETCH_INVALID`: a sketch's colour by its state.
pub const SKETCH_UNDER_DEFINED: [u8; 3] = [0x7a, 0x95, 0xff];
pub const SKETCH_FULLY_DEFINED: [u8; 3] = [0xee, 0xee, 0xed];
pub const SKETCH_OVER_DEFINED: [u8; 3] = [0xff, 0x38, 0x65];
pub const SKETCH_INVALID: [u8; 3] = [0xf2, 0xc9, 0x4c];

/// A sketch's colour in `state`, as the egui app's `theme::sketch_state_colour`.
pub fn sketch_state_colour(state: silico_core::sketch_states::SketchState) -> [u8; 3] {
    use silico_core::sketch_states::SketchState;
    match state {
        SketchState::UnderDefined => SKETCH_UNDER_DEFINED,
        SketchState::FullyDefined => SKETCH_FULLY_DEFINED,
        SketchState::OverDefined | SketchState::NoSolution => SKETCH_OVER_DEFINED,
        SketchState::Invalid => SKETCH_INVALID,
    }
}

/// `VIEWPORT_HOVER_TINT` and its amount: a hovered face's tint, white.
pub const VIEWPORT_HOVER_TINT: [u8; 3] = [0xff, 0xff, 0xff];
pub const VIEWPORT_HOVER_TINT_AMOUNT: f32 = 0.28;
/// `SELECTION_BG`, a pressed toggle's fill (the nav bar's Orbit while it's on) and a menu
/// item's under the pointer.
pub const SELECTION_BG: u32 = 0x186add;
/// `WIDGET_BG` (GRAY_300), a button's fill at rest.
pub const WIDGET_BG: u32 = 0x2c2b2b;
