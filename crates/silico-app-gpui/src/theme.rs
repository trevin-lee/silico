//! The colours the app draws with: the values it shares with the egui app, `silico_ui::theme`'s
//! (docs/design/gpui-port.md, section 5), re-exported here, GPUI's form of one ([`rgb`]), and
//! the one value of the spike's own, [`VIEWPORT_BG`].

pub use silico_ui::theme::*;

/// `colour` as GPUI's colour, its alpha kept: in place of `gpui::rgb`, which takes a hex value.
pub fn rgb(colour: Rgba8) -> gpui::Rgba {
    gpui::rgba(u32::from_be_bytes(colour))
}

/// The viewport's background: the middle of the prototype's viewport gradient (0x141517 to
/// 0x2a2c30, [`VIEWPORT_BG_TOP`] to [`VIEWPORT_BG_BOTTOM`]), which the spike draws flat. Also
/// the colour the window shows where the viewport's view hasn't caught up with its pane, as
/// the window is resized.
pub const VIEWPORT_BG: Rgba8 = rgba8(0x1f2023);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_gpuis_with_its_alpha() {
        // GPUI's channels are fractions of 1: each byte over 255.
        let colour = rgb([0x18, 0x6a, 0xdd, 0xff]);
        assert_eq!(
            [colour.r, colour.g, colour.b, colour.a],
            [24.0 / 255.0, 106.0 / 255.0, 221.0 / 255.0, 1.0]
        );
        let clear = rgb([0xff, 0x00, 0x80, 0x00]);
        assert_eq!(
            [clear.r, clear.g, clear.b, clear.a],
            [1.0, 0.0, 128.0 / 255.0, 0.0]
        );
        assert_eq!(rgb(PANEL_BG), gpui::rgb(0x0d0d0d));
    }

    #[test]
    fn the_viewports_background_is_the_middle_of_its_gradient() {
        // (0x14 + 0x2a) / 2 = 0x1f, (0x15 + 0x2c) / 2 = 0x20 (rounded down), (0x17 + 0x30) / 2
        // = 0x23 (rounded down).
        assert_eq!(VIEWPORT_BG, [0x1f, 0x20, 0x23, 0xff]);
    }
}
