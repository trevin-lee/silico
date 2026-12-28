//! The colours the app draws with: the values it shares with the egui app, `silico_ui::theme`'s
//! (docs/design/gpui-port.md, section 5), re-exported here, GPUI's form of a colour ([`rgba`]) and
//! of a shadow ([`shadow`]), and the one value of the spike's own, [`VIEWPORT_BG`].

pub use silico_ui::theme::*;

/// `colour` as GPUI's colour, its alpha kept, as `gpui::rgba` makes one from a hex value.
pub fn rgba(colour: Rgba8) -> gpui::Rgba {
    gpui::rgba(u32::from_be_bytes(colour))
}

/// `shadow` as GPUI's shadow: its blur the deviation of GPUI's Gaussian, half CSS's radius.
pub fn shadow(shadow: Shadow) -> gpui::BoxShadow {
    let [right, down] = shadow.offset.map(|points| gpui::px(f32::from(points)));
    gpui::BoxShadow::new(right, down, rgba(shadow.colour).into())
        .blur_radius(gpui::px(f32::from(shadow.blur) / 2.0))
}

/// The viewport's background: the middle of the prototype's viewport gradient,
/// [`VIEWPORT_BG_TOP`] to [`VIEWPORT_BG_BOTTOM`], which the spike draws flat. Also the colour
/// the window shows where the viewport's view hasn't caught up with its pane, as the window is
/// resized.
pub const VIEWPORT_BG: Rgba8 = middle(VIEWPORT_BG_TOP, VIEWPORT_BG_BOTTOM);

/// The colour halfway from `a` to `b`, each channel's mean rounded down.
const fn middle(a: Rgba8, b: Rgba8) -> Rgba8 {
    [
        a[0].midpoint(b[0]),
        a[1].midpoint(b[1]),
        a[2].midpoint(b[2]),
        a[3].midpoint(b[3]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_gpuis_with_its_alpha() {
        // GPUI's channels are fractions of 1: each byte over 255.
        let colour = rgba([0x18, 0x6a, 0xdd, 0xff]);
        assert_eq!(
            [colour.r, colour.g, colour.b, colour.a],
            [24.0 / 255.0, 106.0 / 255.0, 221.0 / 255.0, 1.0]
        );
        let clear = rgba([0xff, 0x00, 0x80, 0x00]);
        assert_eq!(
            [clear.r, clear.g, clear.b, clear.a],
            [1.0, 0.0, 128.0 / 255.0, 0.0]
        );
        assert_eq!(rgba(PANEL_BG), gpui::rgb(0x0d0d0d));
    }

    #[test]
    fn a_shadow_is_gpuis_with_half_csss_blur() {
        // The prototype's `0 4px 14px rgba(0,0,0,.5)`. CSS's Gaussian deviates by half its
        // radius; GPUI's by its `blur_radius`.
        let cast = shadow(NAVIGATION_BAR_SHADOW);
        assert_eq!(cast.offset, gpui::point(gpui::px(0.0), gpui::px(4.0)));
        assert_eq!(cast.blur_radius, gpui::px(7.0));
        assert_eq!(cast.spread_radius, gpui::px(0.0));
        assert_eq!(cast.color, gpui::rgba(0x0000_0080).into());
    }

    #[test]
    fn the_viewports_background_is_the_middle_of_its_gradient() {
        // By hand, from the gradient's ends, #141517 and #2a2c30: (0x14 + 0x2a) / 2 = 0x1f,
        // (0x15 + 0x2c) / 2 = 0x20 (rounded down), (0x17 + 0x30) / 2 = 0x23 (rounded down).
        assert_eq!(VIEWPORT_BG, [0x1f, 0x20, 0x23, 0xff]);
        // Each channel on its own, rounded down, the alpha too.
        assert_eq!(
            middle([0x00, 0x01, 0xfe, 0x80], [0x01, 0x04, 0xff, 0x00]),
            [0x00, 0x02, 0xfe, 0x40]
        );
    }
}
