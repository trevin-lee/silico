//! The app's icons, `silico_ui::icons`', drawn by egui_extras' SVG loader (resvg, offline):
//! each an [`egui::Image`] ([`IconImage`]) tinted the text's colour ([`icon`]) unless told
//! otherwise.
//!
//! The loaders are installed by [`crate::theme::apply`]; with none installed, an icon draws
//! nothing.

use std::borrow::Cow;

use eframe::egui::{self, ImageSource, Vec2, load::Bytes};

pub use silico_ui::icons::{ICON_SIZE, Icon, IconSize, TOOLBAR_ICON_SIZE};

use crate::theme;

/// An icon as egui draws it.
pub trait IconImage {
    /// Its image at `size`, exactly that many points square, tinted the text's colour
    /// ([`theme::TEXT_DEFAULT`]); `.tint(…)` gives it another.
    fn image(self, size: IconSize) -> egui::Image<'static>;
}

impl IconImage for Icon {
    fn image(self, size: IconSize) -> egui::Image<'static> {
        egui::Image::new(ImageSource::Bytes {
            uri: Cow::Borrowed(self.uri(size)),
            bytes: Bytes::Static(self.svg(size).as_bytes()),
        })
        .fit_to_exact_size(Vec2::splat(size.points()))
        .tint(theme::TEXT_DEFAULT)
    }
}

/// `icon`'s image for a row, a menu, or a tree ([`ICON_SIZE`]), tinted the text's colour.
pub fn icon(icon: Icon) -> egui::Image<'static> {
    icon.image(IconSize::Small)
}

/// `icon`'s image for a toolbar button ([`TOOLBAR_ICON_SIZE`]), tinted the text's colour.
pub fn toolbar_icon(icon: Icon) -> egui::Image<'static> {
    icon.image(IconSize::Toolbar)
}

#[cfg(test)]
mod tests {
    use eframe::egui::load::{ImagePoll, SizeHint};

    use super::*;

    #[test]
    fn each_icon_parses_and_draws_white_strokes_at_both_sizes() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        for &icon in Icon::ALL {
            for size in [IconSize::Small, IconSize::Toolbar] {
                let uri = icon.uri(size);
                ctx.include_bytes(uri, Bytes::Static(icon.svg(size).as_bytes()));
                // Drawn at twice its size in pixels, as on a Retina display.
                let side = 2 * size.points() as u32;
                let hint = SizeHint::Size {
                    width: side,
                    height: side,
                    maintain_aspect_ratio: true,
                };
                let image = match ctx.try_load_image(uri, hint) {
                    Ok(ImagePoll::Ready { image }) => image,
                    Ok(ImagePoll::Pending { .. }) => panic!("{} at {size:?}: pending", icon.name()),
                    Err(e) => panic!("{} at {size:?}: {e}", icon.name()),
                };
                assert_eq!(image.size, [side as usize; 2], "{}", icon.name());
                let inked = image.pixels.iter().filter(|p| p.a() > 0).count();
                // Something drawn, and not a filled square: a stroke covers some of the
                // grid, never all of it.
                assert!(
                    inked > 0 && inked < image.pixels.len(),
                    "{} at {size:?}: {inked} of {} pixels inked",
                    icon.name(),
                    image.pixels.len()
                );
                // White (premultiplied: each channel its alpha) so a tint gives the colour;
                // the logo's one blue stroke aside.
                if icon != Icon::Logo {
                    for p in &image.pixels {
                        assert!(
                            p.r() == p.a() && p.g() == p.a() && p.b() == p.a(),
                            "{} at {size:?}: {p:?} isn't white",
                            icon.name()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_icons_image_is_its_size_and_tinted_the_texts_colour() {
        for (image, uri, side) in [
            (icon(Icon::Pad), "bytes://silico/icons/pad.svg", 14.0),
            (
                toolbar_icon(Icon::Pad),
                "bytes://silico/icons/pad-toolbar.svg",
                20.0,
            ),
        ] {
            assert_eq!(image.uri(), Some(uri));
            // Whatever room it's given, and whatever the SVG's own size.
            for room in [Vec2::splat(8.0), Vec2::splat(400.0)] {
                assert_eq!(
                    image.calc_size(room, Some(Vec2::splat(20.0))),
                    Vec2::splat(side)
                );
            }
            assert_eq!(
                image.image_options().tint,
                egui::Color32::from_rgb(0xcf, 0xcf, 0xcf)
            );
        }
    }
}
